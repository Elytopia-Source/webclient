use std::process::Command;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::WebViewBuilder;

fn home_url() -> &'static str {
    "https://testersonly.elytopia.xyz"
}

fn allowed_hosts() -> [&'static str; 7] {
    [
        "testersonly.elytopia.xyz",
        "elytopia.xyz",
        "webplay.elytopia.xyz",
        "api.elytopia.xyz",
        "challenges.cloudflare.com",
        "giphy.com",
        "klipy.com",
    ]
}

fn inside_schemes() -> [&'static str; 4] {
    ["about:blank", "about:srcdoc", "data:", "blob:"]
}

fn native_client_path() -> String {
    std::env::var("ELYTOPIA_NATIVE_CLIENT").unwrap_or_else(|_| "/usr/bin/elytopia-client".to_string())
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.split(':').next()?;
    Some(host.to_ascii_lowercase())
}

fn is_allowed(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if inside_schemes().iter().any(|scheme| lower.starts_with(scheme)) {
        return true;
    }
    host_of(url).is_some_and(|host| {
        allowed_hosts()
            .iter()
            .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
    })
}

fn play_game_id(argument: &str) -> Option<String> {
    let id = argument.strip_prefix("elytopia://play/")?.trim_end_matches('/');
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        Some(id.to_string())
    } else {
        None
    }
}

fn open_external(url: &str) {
    #[cfg(target_os = "windows")]
    let result = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = Command::new("xdg-open").arg(url).spawn();
    if let Err(error) = result {
        eprintln!("could not open {url}: {error}");
    }
}

fn launch_native_client(game_id: &str) -> std::io::Result<()> {
    Command::new(native_client_path())
        .arg("--game")
        .arg(game_id)
        .spawn()
        .map(|_| ())
}

fn main() -> wry::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if let Some(game_id) = arguments.iter().find_map(|argument| play_game_id(argument)) {
        if let Err(error) = launch_native_client(&game_id) {
            eprintln!("could not start the native client: {error}");
        }
        return Ok(());
    }

    if std::env::var_os("GDK_BACKEND").is_none() {
        std::env::set_var("GDK_BACKEND", "wayland");
    }

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Elytopia")
        .with_inner_size(LogicalSize::new(1280.0, 720.0))
        .build(&event_loop)
        .expect("the window could not be created");

    let navigation = |url: String| {
        if is_allowed(&url) {
            true
        } else {
            open_external(&url);
            false
        }
    };

    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        WebViewBuilder::new_gtk(window.default_vbox().expect("the window has no GTK box"))
            .with_url(home_url())
            .with_navigation_handler(navigation)
            .build()?
    };
    #[cfg(not(target_os = "linux"))]
    let webview = WebViewBuilder::new(&window)
        .with_url(home_url())
        .with_navigation_handler(navigation)
        .build()?;

    std::mem::forget(webview);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elytopia_hosts_are_allowed() {
        assert!(is_allowed("https://testersonly.elytopia.xyz/"));
        assert!(is_allowed("https://elytopia.xyz/"));
        assert!(is_allowed("https://webplay.elytopia.xyz/play/3/guest/1"));
        assert!(is_allowed("https://api.elytopia.xyz/api/me?x=1"));
    }

    #[test]
    fn captcha_and_gif_services_are_allowed() {
        assert!(is_allowed("https://challenges.cloudflare.com/cdn-cgi/challenge-platform/h/b/turnstile/f/av0/rch/b3ucw/0x4AAAAAADbDVZy70y8umxfR/auto/fbE/crashed_retry/normal?lang=auto"));
        assert!(is_allowed("https://giphy.com/search/cats"));
        assert!(is_allowed("https://media.giphy.com/media/x/giphy.gif"));
        assert!(is_allowed("https://klipy.com/gifs/cats"));
        assert!(is_allowed("https://static.klipy.com/a.gif"));
    }

    #[test]
    fn blank_and_data_frames_stay_inside() {
        assert!(is_allowed("about:blank"));
        assert!(is_allowed("data:text/html,hi"));
        assert!(is_allowed("blob:https://elytopia.xyz/abc"));
    }

    #[test]
    fn other_hosts_and_schemes_are_refused() {
        assert!(!is_allowed("https://example.com/"));
        assert!(!is_allowed("https://elytopia.xyz.evil.com/"));
        assert!(!is_allowed("https://notgiphy.com/"));
        assert!(!is_allowed("http://localhost:3000/"));
        assert!(!is_allowed("elytopia://play/3"));
    }

    #[test]
    fn host_parsing_ignores_port_and_path() {
        assert_eq!(host_of("https://Elytopia.XYZ:443/a/b?c#d").as_deref(), Some("elytopia.xyz"));
    }

    #[test]
    fn play_links_give_the_game_id() {
        assert_eq!(play_game_id("elytopia://play/3").as_deref(), Some("3"));
        assert_eq!(play_game_id("elytopia://play/42/").as_deref(), Some("42"));
        assert_eq!(play_game_id("elytopia://play/abc"), None);
        assert_eq!(play_game_id("elytopia://play/"), None);
        assert_eq!(play_game_id("https://elytopia.xyz"), None);
    }
}
