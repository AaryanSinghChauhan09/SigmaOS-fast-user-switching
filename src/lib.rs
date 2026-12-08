#![forbid(unsafe_code)]
//! SigmaOS-fast-user-switching — seat/session graph for FUS.
//!
//! Models logind seats→sessions; computes whether a target user can
//! start a new graphical session on a seat, and builds
//! activate-session plans.

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Seat {
    pub name: String,
    pub sessions: Vec<String>, // session ids
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub uid: u32,
    pub user: String,
    pub seat: Option<String>,
    pub tty: Option<String>,
    pub type_: String,
    pub class: String,
    pub active: bool,
}

/// Parse `loginctl list-seats --no-legend` → seat names.
pub fn parse_seats(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

/// Parse `loginctl list-sessions --no-legend` extended columns.
pub fn parse_sessions(text: &str) -> Vec<Session> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 3 {
                return None;
            }
            Some(Session {
                id: f[0].to_string(),
                uid: f[1].parse().unwrap_or(0),
                user: f[2].to_string(),
                seat: f.get(3).filter(|s| **s != "-").map(|s| s.to_string()),
                tty: f.get(4).filter(|s| **s != "-").map(|s| s.to_string()),
                type_: f
                    .get(5)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "-".into()),
                class: f
                    .get(6)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "-".into()),
                active: f.get(7).is_some_and(|s| *s == "yes"),
            })
        })
        .collect()
}

/// Build seat→session-id map.
pub fn seat_map(sessions: &[Session]) -> BTreeMap<String, Vec<String>> {
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in sessions {
        if let Some(seat) = &s.seat {
            m.entry(seat.clone()).or_default().push(s.id.clone());
        }
    }
    m
}

/// Can `user` start a session on a seat with `seat_sessions`?
pub fn can_switch(seat_sessions: &[&Session], user: &str, fus_capable: bool) -> bool {
    if seat_sessions.is_empty() {
        return true;
    }
    if seat_sessions.iter().all(|s| s.user == user) {
        return true;
    }
    fus_capable
}

/// Pick best seat for `user`: existing session > empty > fus-capable.
pub fn pick_seat<'a>(
    seats: &'a [Seat],
    sessions: &'a [Session],
    user: &str,
    fus_capable: &dyn Fn(&str) -> bool,
) -> Option<&'a Seat> {
    for seat in seats {
        if seat
            .sessions
            .iter()
            .any(|id| sessions.iter().any(|s| &s.id == id && s.user == user))
        {
            return Some(seat);
        }
    }
    for seat in seats {
        if seat.sessions.is_empty() {
            return Some(seat);
        }
    }
    seats.iter().find(|seat| fus_capable(&seat.name))
}

/// Activate-session argv plan.
pub fn activate_argv(session_id: &str) -> Vec<String> {
    vec![
        "loginctl".into(),
        "activate-session".into(),
        session_id.into(),
    ]
}

/// Terminate-session argv plan.
pub fn terminate_argv(session_id: &str) -> Vec<String> {
    vec![
        "loginctl".into(),
        "terminate-session".into(),
        session_id.into(),
    ]
}

/// Graphical sessions only (type=wayland/x11 or class=user + tty).
pub fn graphical_sessions(sessions: &[Session]) -> Vec<&Session> {
    sessions
        .iter()
        .filter(|s| matches!(s.type_.as_str(), "wayland" | "x11") || s.class == "user")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sess(id: &str, user: &str, seat: Option<&str>) -> Session {
        Session {
            id: id.into(),
            uid: 1000,
            user: user.into(),
            seat: seat.map(str::to_string),
            tty: None,
            type_: "wayland".into(),
            class: "user".into(),
            active: false,
        }
    }

    #[test]
    fn parse_sessions_columns() {
        let t = "3 1000 alice seat0 tty2 wayland user yes\n4 0 root - - - system no\n";
        let v = parse_sessions(t);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].seat.as_deref(), Some("seat0"));
        assert!(v[0].active);
        assert!(!v[1].active);
    }

    #[test]
    fn can_switch_rules() {
        let a = sess("1", "alice", Some("seat0"));
        let b = sess("2", "bob", Some("seat0"));
        assert!(can_switch(&[&a], "alice", false));
        assert!(!can_switch(&[&a], "bob", false));
        assert!(can_switch(&[&a], "bob", true));
        assert!(can_switch(&[], "carol", false));
        let _ = b;
    }

    #[test]
    fn pick_seat_prefers_existing() {
        let s1 = sess("1", "alice", Some("seat0"));
        let s2 = sess("2", "bob", Some("seat1"));
        let sessions = vec![s1, s2];
        let seats = vec![
            Seat {
                name: "seat0".into(),
                sessions: vec!["1".into()],
            },
            Seat {
                name: "seat1".into(),
                sessions: vec!["2".into()],
            },
        ];
        let seat = pick_seat(&seats, &sessions, "bob", &|_| false).unwrap();
        assert_eq!(seat.name, "seat1");
    }

    #[test]
    fn graphical_filter() {
        let s = vec![sess("1", "a", None)];
        assert_eq!(graphical_sessions(&s).len(), 1);
    }
}
