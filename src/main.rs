#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-fus — fast user switching CLI.
//!
//! Usage:
//!   sigmaos-fus seats|sessions            # inventory
//!   sigmaos-fus switch <user> [seat]      # plan session for user
//!   sigmaos-fus activate <session-id> [--yes]

use fast_user_switching as lib;
use std::process::ExitCode;

fn fus_capable_default(_seat: &str) -> bool {
    // seat0/seat1 with logind typically support FUS on systemd ≥v230;
    // treat all seats as capable unless overridden.
    true
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: sigmaos-fus <seats|sessions|switch|activate> ...");
        return ExitCode::from(2);
    }
    let yes = args.iter().any(|a| a == "--yes");
    match args[1].as_str() {
        "seats" => {
            let out = std::process::Command::new("loginctl")
                .args(["list-seats", "--no-legend"])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    for name in lib::parse_seats(&String::from_utf8_lossy(&o.stdout)) {
                        println!("{name}");
                    }
                    ExitCode::SUCCESS
                }
                _ => {
                    eprintln!("loginctl unavailable");
                    ExitCode::FAILURE
                }
            }
        }
        "sessions" => {
            let out = std::process::Command::new("loginctl")
                .args(["list-sessions", "--no-legend"])
                .output();
            match out {
                Ok(o) if o.status.success() => {
                    for s in lib::parse_sessions(&String::from_utf8_lossy(&o.stdout)) {
                        println!(
                            "{:<4} uid {:<6} {:<12} seat={:?} tty={:?} type={} active={}",
                            s.id, s.uid, s.user, s.seat, s.tty, s.type_, s.active
                        );
                    }
                    ExitCode::SUCCESS
                }
                _ => {
                    eprintln!("loginctl unavailable");
                    ExitCode::FAILURE
                }
            }
        }
        "switch" => {
            let Some(user) = args.get(2) else {
                eprintln!("usage: sigmaos-fus switch <user>");
                return ExitCode::from(2);
            };
            // gather state
            let seats_out = std::process::Command::new("loginctl")
                .args(["list-seats", "--no-legend"])
                .output();
            let sess_out = std::process::Command::new("loginctl")
                .args(["list-sessions", "--no-legend"])
                .output();
            let (Ok(so), Ok(vo)) = (seats_out, sess_out) else {
                eprintln!("loginctl unavailable");
                return ExitCode::FAILURE;
            };
            if !so.status.success() || !vo.status.success() {
                eprintln!("loginctl failed");
                return ExitCode::FAILURE;
            }
            let seat_names = lib::parse_seats(&String::from_utf8_lossy(&so.stdout));
            let sessions = lib::parse_sessions(&String::from_utf8_lossy(&vo.stdout));
            let smap = lib::seat_map(&sessions);
            let seats: Vec<lib::Seat> = seat_names
                .iter()
                .map(|n| lib::Seat {
                    name: n.clone(),
                    sessions: smap.get(n).cloned().unwrap_or_default(),
                })
                .collect();
            match lib::pick_seat(&seats, &sessions, user, &fus_capable_default) {
                Some(seat) => {
                    println!("seat {} selected for {user}", seat.name);
                    // find session id to activate if exists
                    if let Some(sid) = seat.sessions.first() {
                        let argv = lib::activate_argv(sid);
                        println!("# activate plan: {}", argv.join(" "));
                        if yes {
                            let _ = std::process::Command::new(&argv[0])
                                .args(&argv[1..])
                                .status();
                        }
                    } else {
                        println!("# seat is free — launch a new session for {user} manually");
                    }
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("no seat available for {user}");
                    ExitCode::FAILURE
                }
            }
        }
        "activate" => {
            let Some(sid) = args.get(2) else {
                eprintln!("usage: sigmaos-fus activate <session-id> [--yes]");
                return ExitCode::from(2);
            };
            let argv = lib::activate_argv(sid);
            if !yes {
                println!("# plan: {}", argv.join(" "));
                return ExitCode::SUCCESS;
            }
            match std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .status()
            {
                Ok(s) if s.success() => ExitCode::SUCCESS,
                Ok(s) => ExitCode::from(s.code().unwrap_or(1) as u8),
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: sigmaos-fus <seats|sessions|switch|activate> ...");
            ExitCode::from(2)
        }
    }
}
