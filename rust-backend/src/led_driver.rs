// led_driver.rs
// RGB Keyboard LED Driver
// Handles low-level communication with the RGB keyboard controller

use hidapi::{HidApi, HidDevice};

use std::sync::{Arc, Mutex};

const VID: u16 = 0x048d;
const PID: u16 = 0xc693;
pub const NUM_ZONES: usize = 24;


#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Color { 
    pub r: u8, 
    pub g: u8, 
    pub b: u8 
}

impl Color {
    pub fn new(r: u8, g: u8, b: u8) -> Self { 
        Color { r, g, b } 
    }
    
    pub fn black() -> Self { 
        Color::new(0, 0, 0) 
    }
    
    pub fn white() -> Self { 
        Color::new(255, 255, 255) 
    }
    
    pub fn red() -> Self { 
        Color::new(255, 0, 0) 
    }
    
    pub fn green() -> Self { 
        Color::new(0, 255, 0) 
    }
    
    pub fn blue() -> Self { 
        Color::new(0, 0, 255) 
    }
    
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let h = h / 60.0;
        let i = h.floor() as i32 % 6;
        let f = h - h.floor();
        let p = v * (1.0 - s);
        let q = v * (1.0 - f * s);
        let t = v * (1.0 - (1.0 - f) * s);
        let (r, g, b) = match i {
            0 => (v, t, p), 
            1 => (q, v, p), 
            2 => (p, v, t),
            3 => (p, q, v), 
            4 => (t, p, v), 
            _ => (v, p, q),
        };
        Color::new((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
    }

    /// Legacy linear scale (kept for unit tests / internal uses)
    pub fn scale(&self, brightness: f32) -> Self {
        Color::new(
            (self.r as f32 * brightness.clamp(0.0, 1.0)) as u8,
            (self.g as f32 * brightness.clamp(0.0, 1.0)) as u8,
            (self.b as f32 * brightness.clamp(0.0, 1.0)) as u8,
        )
    }

    /// Perceptual brightness scaling to apply as the FINAL pass before HID write.
    /// Uses a simple gamma approximation (gamma = 2.2): multiplier = b^(1/2.2).
    /// This keeps perceived brightness approximately linear to the slider.
    pub fn perceptual_scale(&self, brightness: f32) -> Self {
        let b = brightness.clamp(0.0, 1.0);
        let m = if b <= 0.0 { 0.0 } else { b.powf(1.0 / 2.2) };
        Color::new(
            (self.r as f32 * m).round().clamp(0.0, 255.0) as u8,
            (self.g as f32 * m).round().clamp(0.0, 255.0) as u8,
            (self.b as f32 * m).round().clamp(0.0, 255.0) as u8,
        )
    }
    
    pub fn lerp(&self, other: &Color, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Color::new(
            (self.r as f32 + (other.r as f32 - self.r as f32) * t) as u8,
            (self.g as f32 + (other.g as f32 - self.g as f32) * t) as u8,
            (self.b as f32 + (other.b as f32 - self.b as f32) * t) as u8,
        )
    }
}


pub struct LedController {
    device: Option<HidDevice>,
    frame_buffer: [Color; NUM_ZONES],
    ui_frame: Arc<Mutex<Vec<Color>>>, //frontend-visible frame
    brightness: f32, // global brightness (0.0 - 1.0), applied as final pass
    pub suspend_flushing: bool,
}

impl LedController {
    pub fn new(ui_frame: Arc<Mutex<Vec<Color>>>) -> Self {
        LedController { 
            device: None, 
            frame_buffer: [Color::black(); NUM_ZONES],
            ui_frame,
            brightness: 1.0,
            suspend_flushing: false,
        }
        
    }

    /// Connect to the RGB keyboard controller (interface 1)
    pub fn connect(&mut self) -> Result<(), String> {
        self.connect_device(VID, PID)
    }

    /// Connect to the RGB keyboard controller with custom VID/PID (interface 1)
    pub fn connect_device(&mut self, vid: u16, pid: u16) -> Result<(), String> {

        let api = HidApi::new().map_err(|e| e.to_string())?;
        
        // Find device with interface 1 (RGB controller)
        for device_info in api.device_list() {
            if device_info.vendor_id() == vid 
                && device_info.product_id() == pid 
                && device_info.interface_number() == 1 
            {
                self.device = api.open_path(device_info.path()).ok();
                if self.device.is_some() {
                    // Run the full LampArray discovery and force a real
                    // AutonomousMode 1 -> 0 transition to take control.
                    match self.set_autonomous_mode(false) {
                        Ok(()) => {
                            println!("[LedController] Host control acquired (LampArray takeover).");
                        }
                        Err(e) => {
                            eprintln!("[LedController] Failed to take host control: {}", e);
                            self.device = None;
                            return Err(e);
                        }
                    }
                    return Ok(());
                }
            }
        }
        
        Err(format!("LED device with VID {:04x} PID {:04x} not found on interface 1", vid, pid))
    }

    /// Set global brightness (0.0 - 1.0). This is applied only when writing to the device/UI frame.
    pub fn set_brightness(&mut self, b: f32) {
        self.brightness = b.clamp(0.0, 1.0);
    }

    /// Read current global brightness
    pub fn brightness(&self) -> f32 {
        self.brightness
    }

    /// Check if the controller is connected
    pub fn is_connected(&self) -> bool { 
        self.device.is_some() 
    }

    /// Disconnect from the device
    pub fn disconnect(&mut self) {
        if self.device.is_some() {
            let _ = self.set_autonomous_mode(true);
        }
        self.device = None;
    }

    /// Drop the current (potentially stale) HID handle and reconnect.
    /// Called automatically by the effect loop after detecting a resume from sleep.
    pub fn reconnect(&mut self) -> Result<(), String> {
        self.device = None;
        self.connect()
    }

    // ===================================================================
    // BUFFER MANAGEMENT
    // ===================================================================

    /// Set a specific zone color in the frame buffer (does not send to device)
    pub fn set_zone(&mut self, zone: usize, color: Color) {
        if zone < NUM_ZONES { 
            self.frame_buffer[zone] = color; 
        }
    }

    /// Get the color of a specific zone from the frame buffer
    pub fn get_zone(&self, zone: usize) -> Color {
        self.frame_buffer.get(zone).cloned().unwrap_or(Color::black())
    }
    
    /// Get a reference to the entire frame buffer
    pub fn get_buffer(&self) -> &[Color; NUM_ZONES] {
        &self.frame_buffer
    }
    
    /// Get the frame buffer as a Vec (useful for cloning/sending to frontend)
    pub fn get_buffer_vec(&self) -> Vec<Color> {
        self.frame_buffer.to_vec()
    }
    
    /// Set the entire frame buffer
    pub fn set_buffer(&mut self, buffer: [Color; NUM_ZONES]) {
        self.frame_buffer = buffer;
    }

    /// Fill the entire frame buffer with a single color (does not send to device)
    pub fn fill(&mut self, color: Color) {
        self.frame_buffer = [color; NUM_ZONES];
    }

    // ===================================================================
    // COMMAND 0x05: ZONE RANGE (Efficient for solid colors/ranges)
    // ===================================================================

    /// Set a range of zones to a specific color using command 0x05
    /// This command applies immediately and is more efficient for solid colors
    /// 
    /// Format: [0x05, 0x01, start_zone, 0x00, end_zone, 0x00, R, G, B, 0x01]
    /// 
    /// # Arguments
    /// * `start` - Starting zone (0-23)
    /// * `end` - Ending zone (0-23)
    /// * `color` - RGB color to apply
    /// Set a range of zones to a specific color using command 0x05
    /// This command applies immediately and is more efficient for solid colors
    /// 
    /// Format: [0x05, 0x01, start_zone, 0x00, end_zone, 0x00, R, G, B, 0x01]
    /// 
    /// # Arguments
    /// * `start` - Starting zone (0-23)
    /// * `end` - Ending zone (0-23)
    /// * `color` - RGB color to apply
    pub fn set_range(&mut self, start: u8, end: u8, color: Color) -> Result<(), String> {
        if start > 23 || end > 23 || start > end {
            return Err(format!("Invalid zone range: {}-{}", start, end));
        }

        // Update internal frame buffer (logical color) to keep state synchronized
        for i in start..=end {
            self.frame_buffer[i as usize] = color;
        }

        if !self.suspend_flushing {
            let device = self.device.as_ref().ok_or("Not connected")?;
            // Compute perceptually-scaled color for the device/UI (do NOT replace logical buffer)
            let scaled = color.perceptual_scale(self.brightness);
            
            let buf = vec![
                0x05,     // Command: Vendor lighting
                0x01,     // Subcommand: Zone range RGB
                start,    // Start zone index
                0x00,     // Reserved (must be zero)
                end,      // End zone index
                0x00,     // Reserved (must be zero)
                scaled.r,  // Red (0-255)
                scaled.g,  // Green (0-255)
                scaled.b,  // Blue (0-255)
                0x01,     // Apply/Commit (1 = apply immediately)
            ];
            if let Err(e) = device.send_feature_report(&buf) {
                self.device = None;
                return Err(e.to_string());
            }
            
            // Add a delay (10ms for commit/apply) to prevent overwhelming the ITE controller
            std::thread::sleep(std::time::Duration::from_millis(10));
            
            // Update frontend-visible frame with SCALED colors so the UI matches the device
            let mut frame = self.ui_frame.lock().unwrap();
            for i in start..=end {
                frame[i as usize] = scaled;
            }
        }
        Ok(())
    }
    
    /// Set all zones to a single color instantly using command 0x05
    pub fn set_all_instant(&mut self, color: Color) -> Result<(), String> {
        self.set_range(0, 23, color)
    }

    // ===================================================================
    // COMMAND 0x04: INDIVIDUAL ZONES (For complex patterns)
    // ===================================================================

    /// Send a packet with 8 individual zone colors using command 0x04
    /// 
    /// Format: [0x04, 0x08, commit_flag, zone_indices (16 bytes), color_data (32 bytes)]
    /// - Byte 0: 0x04 (Command)
    /// - Byte 1: 0x08 (Number of zones, always 8)
    /// - Byte 2: 0x00 or 0x01 (Commit flag - set to 1 for last packet)
    /// - Bytes 3-18: Zone indices (8 zones × 2 bytes: zone_id, 0x00)
    /// - Bytes 19-50: Color data (8 zones × 4 bytes: R, G, B, 0x01)
    /// 
    /// # Arguments
    /// * `zone_start` - Starting zone index (0, 8, or 16)
    /// * `colors` - Array of exactly 8 colors
    /// * `commit` - Set to true for the last packet to apply changes
    fn send_zone_packet(&mut self, zone_start: u8, colors: &[Color; 8], commit: bool) -> Result<(), String> {
        let device = self.device.as_ref().ok_or("Not connected")?;
        
        let mut buf = vec![
            0x04,                             // Command
            0x08,                             // Number of zones (always 8)
            if commit { 0x01 } else { 0x00 }, // Commit flag
        ];
        
        // Add zone indices (8 zones, 2 bytes each)
        for i in 0..8 {
            buf.push(zone_start + i);  // Zone ID
            buf.push(0x00);            // Spacer
        }
        
        // Add color data (8 zones, 4 bytes each)
        for color in colors {
            buf.push(color.r);  // Red
            buf.push(color.g);  // Green
            buf.push(color.b);  // Blue
            buf.push(0x01);     // Color commit bit
        }
        if let Err(e) = device.send_feature_report(&buf) {
            self.device = None;
            return Err(e.to_string());
        }
        
        // Add a delay to prevent overwhelming the ITE controller (10ms after commit, 5ms between packets)
        let delay_ms = if commit { 10 } else { 5 };
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        
        Ok(())
    }

    /// Flush the frame buffer to the device using command 0x04
    /// Sends all 24 zones in 3 packets (8 zones each)
    /// The last packet has the commit flag set to apply changes
    pub fn flush_buffered(&mut self) -> Result<(), String> {
        if self.suspend_flushing {
            return Ok(());
        }
        // Prepare color arrays for each packet (logical colors)
        let mut colors_0_7 = [Color::black(); 8];
        let mut colors_8_15 = [Color::black(); 8];
        let mut colors_16_23 = [Color::black(); 8];
        
        colors_0_7.copy_from_slice(&self.frame_buffer[0..8]);
        colors_8_15.copy_from_slice(&self.frame_buffer[8..16]);
        colors_16_23.copy_from_slice(&self.frame_buffer[16..24]);

        // Create SCALED copies for sending (perceptual scaling)
        let mut scaled_0_7 = [Color::black(); 8];
        let mut scaled_8_15 = [Color::black(); 8];
        let mut scaled_16_23 = [Color::black(); 8];

        for i in 0..8 {
            scaled_0_7[i] = colors_0_7[i].perceptual_scale(self.brightness);
            scaled_8_15[i] = colors_8_15[i].perceptual_scale(self.brightness);
            scaled_16_23[i] = colors_16_23[i].perceptual_scale(self.brightness);
        }

        // Send zones using SCALED data
        self.send_zone_packet(0, &scaled_0_7, false)?;
        self.send_zone_packet(8, &scaled_8_15, false)?;
        self.send_zone_packet(16, &scaled_16_23, true)?;

        // Update frontend-visible frame with SCALED colors (so UI matches device)
        let mut frame = self.ui_frame.lock().unwrap();
        if frame.len() == 24 {
            for i in 0..8 {
                frame[i] = scaled_0_7[i];
                frame[8 + i] = scaled_8_15[i];
                frame[16 + i] = scaled_16_23[i];
            }
        } else {
            frame.clear();
            frame.extend_from_slice(&[
                scaled_0_7[0], scaled_0_7[1], scaled_0_7[2], scaled_0_7[3], scaled_0_7[4], scaled_0_7[5], scaled_0_7[6], scaled_0_7[7],
                scaled_8_15[0], scaled_8_15[1], scaled_8_15[2], scaled_8_15[3], scaled_8_15[4], scaled_8_15[5], scaled_8_15[6], scaled_8_15[7],
                scaled_16_23[0], scaled_16_23[1], scaled_16_23[2], scaled_16_23[3], scaled_16_23[4], scaled_16_23[5], scaled_16_23[6], scaled_16_23[7],
            ]);
        }
        
        Ok(())
    }

    /// Clear all zones (set to black) using command 0x05
    pub fn clear(&mut self) -> Result<(), String> {
        self.frame_buffer = [Color::black(); NUM_ZONES];
        if !self.suspend_flushing {
            self.set_all_instant(Color::black())?;
        }
        Ok(())
    }

    /// Enable or disable the controller's autonomous (firmware-driven) lighting mode.
    ///
    /// Taking host control does two things:
    /// 1. Runs the USB HID LampArray discovery handshake (attributes report, then
    ///    the lamp map for every lamp), which is what Windows Dynamic Lighting does.
    /// 2. Forces a genuine `AutonomousMode: 1 -> 0` transition.
    ///
    /// The second step matters. The ITE 8258 can fall back to its firmware effect
    /// while its internal LampArrayControlReport state still reads 0 (for example
    /// after S4/hibernate, a power-state change, or a Windows/Linux switch while
    /// standby power keeps the controller alive). Per the HID spec, writing 0 again
    /// while the controller considers itself already host-controlled is a no-op, so
    /// the firmware keeps painting over every frame. A real 1 -> 0 transition is the
    /// only reliable way to reclaim the LEDs.
    pub fn set_autonomous_mode(&mut self, autonomous: bool) -> Result<(), String> {
        let device = self.device.as_ref().ok_or("Not connected")?;

        if autonomous {
            // Hand the LEDs back to the firmware.
            if let Err(e) = device.send_feature_report(&[0x06, 0x01]) {
                self.device = None;
                return Err(e.to_string());
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
            return Ok(());
        }

        // --- FULL LAMPARRAY DISCOVERY HANDSHAKE ---
        // Step 1: Query LampArrayAttributesReport (Report 0x01) to learn the lamp count.
        // This moves the ITE firmware state machine out of STATE_UNINITIALIZED
        // (cold boot / battery drain) into STATE_ATTRIBUTES_DISCOVERED.
        let mut buf1 = [0u8; 64];
        buf1[0] = 0x01;
        let lamp_count = match device.get_feature_report(&mut buf1) {
            Ok(n) if n >= 3 => {
                u16::from_le_bytes([buf1[1], buf1[2]]).clamp(1, NUM_ZONES as u16)
            }
            _ => NUM_ZONES as u16,
        };
        std::thread::sleep(std::time::Duration::from_millis(15));

        // Step 2: Request the attributes of every lamp (Report 0x02 -> 0x03).
        // Windows Dynamic Lighting enumerates the complete lamp map before it
        // takes control; doing the same avoids leaving the firmware half-initialized.
        for lamp in 0..lamp_count {
            let req = [0x02, (lamp & 0xff) as u8, (lamp >> 8) as u8];
            if device.send_feature_report(&req).is_ok() {
                let mut buf3 = [0u8; 64];
                buf3[0] = 0x03;
                let _ = device.get_feature_report(&mut buf3);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        // Step 3: Force a real 1 -> 0 transition on LampArrayControlReport (Report 0x06).
        // 0x00 = Host-controlled, 0x01 = Autonomous mode.
        // Retry once in case the first report lands while the firmware is still settling.
        let mut last_err = String::from("Failed to disable autonomous mode");
        for attempt in 0..2 {
            match device.send_feature_report(&[0x06, 0x01]) {
                Ok(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    match device.send_feature_report(&[0x06, 0x00]) {
                        Ok(_) => {
                            std::thread::sleep(std::time::Duration::from_millis(20));
                            return Ok(());
                        }
                        Err(e) => last_err = e.to_string(),
                    }
                }
                Err(e) => last_err = e.to_string(),
            }
            if attempt == 0 {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }

        self.device = None;
        Err(last_err)
    }

    /// Hand lighting control back to the keyboard firmware without closing the
    /// HID handle. Used on daemon shutdown so the controller is not left in a
    /// stale host-controlled state for the next boot.
    pub fn release_to_firmware(&mut self) -> Result<(), String> {
        let device = self.device.as_ref().ok_or("Not connected")?;
        device
            .send_feature_report(&[0x06, 0x01])
            .map_err(|e| e.to_string())?;
        std::thread::sleep(std::time::Duration::from_millis(15));
        Ok(())
    }

    /// Force manual host takeover:
    /// Re-executes the LampArray discovery handshake protocol, disables autonomous mode,
    /// re-establishes connection if broken/disconnected, and re-applies brightness.
    pub fn force_takeover(&mut self) -> Result<(), String> {
        if !self.is_connected() {
            self.connect()?;
        } else if let Err(_) = self.set_autonomous_mode(false) {
            // If the handle was stale or device reset, reconnect cleanly
            self.reconnect()?;
        }
        let b = self.brightness;
        self.set_brightness(b);
        Ok(())
    }
}

impl Drop for LedController {
    fn drop(&mut self) {
        // Re-enable autonomous (hardware default) mode upon dropping the controller
        self.disconnect();
    }
}



// ===================================================================
// TESTS
// ===================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_creation() {
        let red = Color::red();
        assert_eq!(red.r, 255);
        assert_eq!(red.g, 0);
        assert_eq!(red.b, 0);
    }

    #[test]
    fn test_color_hsv() {
        let red = Color::from_hsv(0.0, 1.0, 1.0);
        assert_eq!(red.r, 255);
        
        let green = Color::from_hsv(120.0, 1.0, 1.0);
        assert_eq!(green.g, 255);
        
        let blue = Color::from_hsv(240.0, 1.0, 1.0);
        assert_eq!(blue.b, 255);
    }

    #[test]
    fn test_color_scale() {
        let white = Color::white();
        let half = white.scale(0.5);
        assert!(half.r > 120 && half.r < 130);
    }

    #[test]
    fn test_perceptual_scale() {
        // perceptual scaling at 0.5 should be noticeably brighter than linear 0.5
        let white = Color::white();
        let p = white.perceptual_scale(0.5);
        // Expect approx 186 (0.5^(1/2.2) * 255 ≈ 186)
        assert!(p.r > 180 && p.r < 195, "perceptual scale produced {}", p.r);
    }

    #[test]
    fn test_color_lerp() {
        let black = Color::black();
        let white = Color::white();
        let gray = black.lerp(&white, 0.5);
        assert!(gray.r > 120 && gray.r < 130);
    }

    #[test]
    fn test_buffer_operations() {
        let ui_frame = Arc::new(Mutex::new(vec![Color::black(); NUM_ZONES]));
        let mut controller = LedController::new(ui_frame);
        
        controller.set_zone(0, Color::red());
        assert_eq!(controller.get_zone(0), Color::red());
        
        controller.fill(Color::blue());
        assert_eq!(controller.get_zone(0), Color::blue());
        assert_eq!(controller.get_zone(23), Color::blue());
    }
}