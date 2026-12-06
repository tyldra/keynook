//! Approval: the person, not a program, says a project may read its keys.
//!
//! The prompt comes from the operating system (Touch ID or the login password on macOS,
//! Windows Hello or the PIN on Windows, a desktop dialog on Linux), where a program that runs
//! commands, such as an agent, can't answer it. With no one able to answer, approval is
//! unavailable and the command fails at once instead of waiting.

/// What is being approved, for the prompt's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub project: String,
    /// The command about to run, when there is one.
    pub command: Option<String>,
    pub keys: usize,
    pub minutes: u32,
}

impl Request {
    /// One sentence for the system prompt, which adds its own "Keynook is trying to" lead on
    /// macOS.
    pub fn reason(&self) -> String {
        // An action rather than keys for a project, such as "turn approval off".
        if self.keys == 0 {
            return self.project.clone();
        }
        let keys = if self.keys == 1 {
            "1 key".to_owned()
        } else {
            format!("{} keys", self.keys)
        };
        let duration = duration_text(self.minutes);
        match &self.command {
            Some(command) => format!(
                "give {keys} to \"{}\" in {} for {duration}",
                shorten(command, 60),
                self.project
            ),
            None => format!("give {keys} to {} for {duration}", self.project),
        }
    }
}

/// "15 minutes", "1 hour", "2 hours 30 minutes".
pub fn duration_text(minutes: u32) -> String {
    let plural = |n: u32, word: &str| {
        if n == 1 {
            format!("1 {word}")
        } else {
            format!("{n} {word}s")
        }
    };
    match (minutes / 60, minutes % 60) {
        (0, m) => plural(m, "minute"),
        (h, 0) => plural(h, "hour"),
        (h, m) => format!("{} {}", plural(h, "hour"), plural(m, "minute")),
    }
}

fn shorten(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit - 1).collect();
    format!("{kept}…")
}

/// The answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Approval {
    Approved,
    Denied,
    /// Nobody can answer here (no desktop session, no biometrics or password set up); the
    /// text says why.
    Unavailable(String),
}

/// Shows the system's prompt.
pub trait Approver: Send + Sync {
    fn approve(&self, request: &Request) -> Approval;
}

/// Gives the same answer every time, for tests.
pub struct FixedApprover(pub Approval);

impl Approver for FixedApprover {
    fn approve(&self, _request: &Request) -> Approval {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_names_the_command_the_project_and_the_time() {
        let request = Request {
            project: "keynook".into(),
            command: Some("npm start".into()),
            keys: 2,
            minutes: 90,
        };
        assert_eq!(
            request.reason(),
            "give 2 keys to \"npm start\" in keynook for 1 hour 30 minutes"
        );
        assert_eq!(duration_text(1), "1 minute");
        assert_eq!(duration_text(120), "2 hours");
    }
}
