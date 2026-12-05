//! Read a single, non-recurring iCalendar invitation or cancellation.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

const MAX_ICS_BYTES: usize = 64 * 1024;
const UNSUPPORTED: [&str; 6] = [
    "RRULE",
    "RDATE",
    "EXRULE",
    "EXDATE",
    "RECURRENCE-ID",
    "DURATION",
];

static CONTENT_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^([A-Za-z0-9-]+)(;(?:[^":]|"[^"]*")*)?:(.*)$"#).unwrap());
static UTC_DATE_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([0-9]{4})([0-9]{2})([0-9]{2})T([0-9]{2})([0-9]{2})([0-9]{2})Z$").unwrap()
});
static MAILBOX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9.!$&'*+\-/=_~]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*$").unwrap()
});
static FOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new("\n[ \t]").unwrap());
static SEQUENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]{1,10}$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InviteFields {
    pub title: String,
    pub start: String,
    pub end: String,
    pub description: String,
    pub location: String,
}

#[derive(Debug)]
pub struct Invitation {
    pub uid: String,
    pub sequence: i64,
    pub organizer: String,
    pub attendees: Vec<String>,
    /// `None` for a cancellation.
    pub fields: Option<InviteFields>,
}

struct Found {
    single: BTreeMap<&'static str, String>,
    attendees: Vec<String>,
}

fn properties(
    lines: &[&str],
    parameters: &[(&'static str, &str)],
    event: bool,
) -> Result<Found, String> {
    let mut found = Found {
        single: BTreeMap::new(),
        attendees: Vec::new(),
    };
    for line in lines {
        let captures = CONTENT_LINE
            .captures(line)
            .ok_or("invalid iCalendar content line")?;
        let name = captures[1].to_ascii_uppercase();
        let params = captures.get(2).map_or("", |m| m.as_str());
        let value = captures[3].to_string();
        if name == "BEGIN" || name == "END" || (event && UNSUPPORTED.contains(&name.as_str())) {
            return Err("unsupported iCalendar component or event property".into());
        }
        let Some((key, pattern)) = parameters.iter().find(|(key, _)| *key == name) else {
            continue;
        };
        if *key == "ATTENDEE" {
            found.attendees.push(value);
            continue;
        }
        let allowed = (*pattern == ".*" || params.is_ascii())
            && Regex::new(&format!("(?i)^(?:{pattern})$"))
                .unwrap()
                .is_match(params);
        if found.single.contains_key(key) || !allowed {
            return Err(format!("duplicate or unsupported {name} property"));
        }
        found.single.insert(key, value);
    }
    Ok(found)
}

fn text(value: &str) -> Result<String, String> {
    let mut output = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            output.push(c);
            continue;
        }
        match chars.next().map(|escaped| escaped.to_lowercase().collect::<String>()) {
            Some(escaped) if escaped == "n" => output.push('\n'),
            Some(escaped) if matches!(escaped.as_str(), "\\" | ";" | ",") => {
                output.push_str(&escaped)
            }
            _ => return Err("invalid iCalendar text escape".into()),
        }
    }
    Ok(output)
}

fn timestamp(value: &str) -> Result<String, String> {
    let captures = UTC_DATE_TIME
        .captures(value)
        .ok_or("invitation times must be UTC DATE-TIME values")?;
    Ok(format!(
        "{}-{}-{}T{}:{}:{}Z",
        &captures[1], &captures[2], &captures[3], &captures[4], &captures[5], &captures[6]
    ))
}

pub fn normalize_mailbox(address: &str) -> Result<String, String> {
    if address.chars().count() > 254 || !MAILBOX.is_match(address) {
        return Err("expected a plain invitation email address".into());
    }
    let (local, domain) = address.rsplit_once('@').unwrap();
    Ok(format!("{local}@{}", domain.to_ascii_lowercase()))
}

fn mailbox_uri(value: &str) -> Result<String, String> {
    match value.get(..7) {
        Some(scheme) if scheme.eq_ignore_ascii_case("mailto:") => normalize_mailbox(&value[7..]),
        _ => Err("invitation participants must use mailto addresses".into()),
    }
}

fn is_control(c: char) -> bool {
    matches!(c, '\x00'..='\x08' | '\x0b'..='\x1f' | '\x7f'..='\u{9f}')
}

pub fn parse_invitation(icalendar: &str) -> Result<Invitation, String> {
    if icalendar.len() > MAX_ICS_BYTES {
        return Err("expected an iCalendar string of at most 64 KiB".into());
    }
    let text_value = icalendar.replace("\r\n", "\n");
    if text_value.chars().any(is_control) {
        return Err("invalid control character in iCalendar".into());
    }
    let unfolded = FOLD.replace_all(&text_value, "");
    let unfolded = unfolded.strip_suffix('\n').unwrap_or(&unfolded);
    let lines: Vec<&str> = unfolded.split('\n').collect();
    let envelope: Vec<String> = lines.iter().map(|line| line.to_uppercase()).collect();
    let count = envelope.len();
    let begin = envelope.iter().position(|line| line == "BEGIN:VEVENT");
    let (Some(begin), true, true) = (
        begin,
        envelope.first().map(String::as_str) == Some("BEGIN:VCALENDAR"),
        count >= 2 && envelope[count - 2] == "END:VEVENT" && envelope[count - 1] == "END:VCALENDAR",
    ) else {
        return Err("expected a VCALENDAR with one VEVENT".into());
    };
    let header = properties(&lines[1..begin], &[("VERSION", ""), ("METHOD", "")], false)?;
    let method = header
        .single
        .get("METHOD")
        .map(|method| method.to_uppercase())
        .unwrap_or_default();
    if header.single.get("VERSION").map(String::as_str) != Some("2.0")
        || !matches!(method.as_str(), "REQUEST" | "CANCEL")
    {
        return Err("expected an iCalendar 2.0 REQUEST or CANCEL".into());
    }
    let language = r"(?:;LANGUAGE=[A-Z0-9-]+)?";
    let datetime = r"(?:;VALUE=DATE-TIME)?";
    let props = properties(
        &lines[begin + 1..count - 2],
        &[
            ("UID", ""),
            ("SEQUENCE", ""),
            ("STATUS", ""),
            ("ORGANIZER", ".*"),
            ("ATTENDEE", ".*"),
            ("SUMMARY", language),
            ("LOCATION", language),
            ("DESCRIPTION", language),
            ("DTSTART", datetime),
            ("DTEND", datetime),
        ],
        true,
    )?;
    let get = |key: &str| props.single.get(key).map(String::as_str).unwrap_or("");
    let uid = text(get("UID"))?;
    if uid.is_empty()
        || uid != uid.trim()
        || uid.contains('\n')
        || uid.contains('\t')
        || uid.len() > 255
    {
        return Err("invalid invitation UID".into());
    }
    let raw_sequence = props.single.get("SEQUENCE").map_or("0", String::as_str);
    let sequence = SEQUENCE
        .is_match(raw_sequence)
        .then(|| raw_sequence.parse::<i64>().ok())
        .flatten()
        .filter(|sequence| *sequence <= 2_147_483_647)
        .ok_or("invalid invitation SEQUENCE")?;
    let organizer = mailbox_uri(get("ORGANIZER"))?;
    let attendees = props
        .attendees
        .iter()
        .map(|value| mailbox_uri(value))
        .collect::<Result<BTreeSet<_>, _>>()?
        .into_iter()
        .collect::<Vec<_>>();
    if method == "CANCEL" {
        if !props.single.contains_key("SEQUENCE") {
            return Err("cancellation requires a SEQUENCE".into());
        }
        return Ok(Invitation {
            uid,
            sequence,
            organizer,
            attendees,
            fields: None,
        });
    }
    let title = text(get("SUMMARY"))?;
    if title.trim().is_empty() || get("STATUS").to_uppercase() == "CANCELLED" {
        return Err("expected a titled, non-cancelled invitation".into());
    }
    if attendees.is_empty() {
        return Err("invitation requires an attendee".into());
    }
    let fields = InviteFields {
        title,
        start: timestamp(get("DTSTART"))?,
        end: timestamp(get("DTEND"))?,
        description: text(get("DESCRIPTION"))?,
        location: text(get("LOCATION"))?,
    };
    Ok(Invitation {
        uid,
        sequence,
        organizer,
        attendees,
        fields: Some(fields),
    })
}
