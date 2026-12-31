//! Display helpers for the overlay server lifecycle state.

use fgc_server::ServerStatus;

/// Short tone name used in CSS modifier classes.
#[must_use]
pub fn status_tone(status: &ServerStatus) -> &'static str {
    match status {
        ServerStatus::Running { .. } => "running",
        ServerStatus::Starting | ServerStatus::Stopping => "busy",
        ServerStatus::Failed(_) => "failed",
        ServerStatus::Stopped => "stopped",
    }
}

/// Connected-client count for status rows and the Overlay health panel.
#[must_use]
pub fn client_count_text(clients: usize) -> String {
    match clients {
        1 => "1 client".to_owned(),
        count => format!("{count} clients"),
    }
}

/// Human-readable status text for the status bar and Overlay view.
#[must_use]
pub fn status_text(status: &ServerStatus) -> String {
    match status {
        ServerStatus::Stopped => "Server stopped".to_owned(),
        ServerStatus::Starting => "Starting server…".to_owned(),
        ServerStatus::Running { clients, .. } => {
            format!("Running · {}", client_count_text(*clients))
        }
        ServerStatus::Stopping => "Stopping server…".to_owned(),
        ServerStatus::Failed(message) => format!("Server failed · {message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_status_reports_client_count() {
        let status = ServerStatus::Running {
            port: 3001,
            clients: 2,
        };
        assert_eq!(status_tone(&status), "running");
        assert_eq!(status_text(&status), "Running · 2 clients");
    }

    #[test]
    fn single_client_uses_singular_text() {
        let status = ServerStatus::Running {
            port: 3001,
            clients: 1,
        };
        assert_eq!(status_text(&status), "Running · 1 client");
    }

    #[test]
    fn transitions_share_the_busy_tone() {
        assert_eq!(status_tone(&ServerStatus::Starting), "busy");
        assert_eq!(status_tone(&ServerStatus::Stopping), "busy");
    }

    #[test]
    fn failures_include_the_message() {
        let status = ServerStatus::Failed("port in use".to_owned());
        assert_eq!(status_tone(&status), "failed");
        assert_eq!(status_text(&status), "Server failed · port in use");
    }

    #[test]
    fn client_count_text_handles_zero_one_and_many() {
        assert_eq!(client_count_text(0), "0 clients");
        assert_eq!(client_count_text(1), "1 client");
        assert_eq!(client_count_text(2), "2 clients");
    }
}
