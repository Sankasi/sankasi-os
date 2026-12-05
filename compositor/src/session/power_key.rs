//! BL3708: what the power button does. Settings > Power writes `power_button_action` to desktop.json ("ask", "suspend", "shutdown");
//! the compositor, which owns the key (logind's HandlePowerKey is ignore), answers it here. Anything unknown asks, the safe choice.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerKey {
    /// the system dialog (Suspend, Restart, Power off, Cancel)
    Ask,
    /// lock, then suspend
    Suspend,
    /// power off at once
    Shutdown,
}

pub fn response(action: &str) -> PowerKey {
    match action {
        "suspend" => PowerKey::Suspend,
        "shutdown" => PowerKey::Shutdown,
        _ => PowerKey::Ask,
    }
}

#[cfg(test)]
mod bl3708_tests {
    use super::*;

    #[test]
    fn bl3708_each_setting_has_its_response_and_unknown_asks() {
        assert_eq!(response("ask"), PowerKey::Ask);
        assert_eq!(response("suspend"), PowerKey::Suspend);
        assert_eq!(response("shutdown"), PowerKey::Shutdown);
        assert_eq!(response(""), PowerKey::Ask);
        assert_eq!(response("hibernate"), PowerKey::Ask);
    }

    #[test]
    fn bl3708_the_setting_in_desktop_json_reaches_the_compositor_config() {
        let c: crate::config::platform_files::DesktopConfig = serde_json::from_str(r#"{"power_button_action":"suspend"}"#).unwrap();
        assert_eq!(response(&c.power_button_action), PowerKey::Suspend);
        assert_eq!(response(&crate::config::platform_files::DesktopConfig::default().power_button_action), PowerKey::Ask);
    }
}
