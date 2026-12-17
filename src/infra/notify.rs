pub fn tier_for_pct(pct: f64) -> u8 {
    if pct >= 100.0 {
        3
    } else if pct >= 90.0 {
        2
    } else if pct >= 75.0 {
        1
    } else {
        0
    }
}

#[cfg(any(target_os = "windows", test))]
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\r' | '\n' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

pub fn send(title: &str, body: &str) {
    #[cfg(target_os = "windows")]
    {
        use base64::engine::general_purpose::STANDARD;
        use base64::Engine as _;
        use std::os::windows::process::CommandExt;

        let t = xml_escape(title);
        let b = xml_escape(body);
        let script = format!(
            "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null; \
             [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] > $null; \
             $xml = New-Object Windows.Data.Xml.Dom.XmlDocument; \
             $xml.LoadXml('<toast><visual><binding template=\"ToastText02\"><text id=\"1\">{t}</text><text id=\"2\">{b}</text></binding></visual></toast>'); \
             $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
             [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Claudly').Show($toast)"
        );
        let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let encoded = STANDARD.encode(utf16);
        let _ = std::thread::Builder::new().name("notify".into()).spawn(move || {
            let _ = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-EncodedCommand", &encoded])
                .creation_flags(0x0800_0000)
                .status();
        });
    }
    #[cfg(target_os = "linux")]
    {
        let title = title.to_string();
        let body = body.to_string();
        let _ = std::thread::Builder::new().name("notify".into()).spawn(move || {
            let _ = std::process::Command::new("notify-send")
                .args(["-a", "Claudly", "--", &title, &body])
                .status();
        });
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (title, body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_escapes_special_characters() {
        assert_eq!(xml_escape("A < B & \"C\"\n"), "A &lt; B &amp; &quot;C&quot; ");
    }

    #[test]
    fn tier_thresholds_match_plan_alerts() {
        assert_eq!(tier_for_pct(74.9), 0);
        assert_eq!(tier_for_pct(75.0), 1);
        assert_eq!(tier_for_pct(90.0), 2);
        assert_eq!(tier_for_pct(100.0), 3);
    }
}
