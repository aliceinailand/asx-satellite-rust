//! Chat / MCP `asx_*sonic::` prefixes: map to a DreamCompute flavor and
//! force the LLM reasoning path (Python/Worker deterministic still works
//! when there is no prefix).
//!
//! OpenStack instance create is **not** invoked from this crate. The table
//! is the boot *plan*. Live boot is the operator / Python sleeve.

use serde_json::{Map, Value};

/// MCP `serverInfo.name` and `/health` `name` for the Alison Scorpion channel.
pub const MCP_SERVER_NAME: &str = "Alison Scorpion Server";

/// DreamCompute gp1 sleeve named by a chat prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavor {
    Semisonic,
    Subsonic,
    Supersonic,
    Lightspeed,
    Warpspeed,
    Hyperspeed,
}

impl Flavor {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Semisonic => "semisonic",
            Self::Subsonic => "subsonic",
            Self::Supersonic => "supersonic",
            Self::Lightspeed => "lightspeed",
            Self::Warpspeed => "warpspeed",
            Self::Hyperspeed => "hyperspeed",
        }
    }

    /// OpenStack flavor name convention matching `gp1.semisonic`.
    pub fn openstack_flavor(self) -> &'static str {
        match self {
            Self::Semisonic => "gp1.semisonic",
            Self::Subsonic => "gp1.subsonic",
            Self::Supersonic => "gp1.supersonic",
            Self::Lightspeed => "gp1.lightspeed",
            Self::Warpspeed => "gp1.warpspeed",
            Self::Hyperspeed => "gp1.hyperspeed",
        }
    }

    pub fn ram_mb(self) -> u32 {
        match self {
            Self::Semisonic => 512,
            Self::Subsonic => 1024,
            Self::Supersonic => 2048,
            Self::Lightspeed => 4096,
            Self::Warpspeed => 8192,
            Self::Hyperspeed => 16384,
        }
    }

    /// Documented hourly USD (operator table 2026-12-27). Not a live quote.
    pub fn hourly_usd(self) -> &'static str {
        match self {
            Self::Semisonic => "0.0075",
            Self::Subsonic => "unlisted",
            Self::Supersonic => "unlisted",
            Self::Lightspeed => "unlisted",
            Self::Warpspeed => "unlisted",
            Self::Hyperspeed => "unlisted",
        }
    }

    pub fn force_llm(self) -> bool {
        true
    }

    pub fn python_handoff(self) -> bool {
        matches!(self, Self::Semisonic)
    }
}

/// Prefix parse result. `remainder` is the prompt after `::`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub flavor: Option<Flavor>,
    pub remainder: String,
}

/// Parse `asx_semisonic::` / `asx__semisonic::` (space optional after `::`).
/// Also accepts the documented typo `asx_warpseed::`.
pub fn parse(text: &str) -> Parsed {
    let t = text.trim_start();
    for (keys, flavor) in PREFIXES {
        for key in *keys {
            if let Some(rest) = strip_key(t, key) {
                return Parsed {
                    flavor: Some(*flavor),
                    remainder: rest.trim_start().to_string(),
                };
            }
        }
    }
    Parsed {
        flavor: None,
        remainder: text.to_string(),
    }
}

const PREFIXES: &[(&[&str], Flavor)] = &[
    (&["asx__semisonic", "asx_semisonic"], Flavor::Semisonic),
    (&["asx_subsonic"], Flavor::Subsonic),
    (&["asx_supersonic"], Flavor::Supersonic),
    (&["asx_lightspeed"], Flavor::Lightspeed),
    (&["asx_warpspeed", "asx_warpseed"], Flavor::Warpspeed),
    (&["asx_hyperspeed"], Flavor::Hyperspeed),
];

fn strip_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let t = text.as_bytes();
    let k = key.as_bytes();
    if t.len() < k.len() + 2 {
        return None;
    }
    if !eq_ignore_ascii(t, k) {
        return None;
    }
    let mut i = k.len();
    while i < t.len() && t[i].is_ascii_whitespace() {
        i += 1;
    }
    if i + 1 >= t.len() || t[i] != b':' || t[i + 1] != b':' {
        return None;
    }
    i += 2;
    Some(&text[i..])
}

fn eq_ignore_ascii(text: &[u8], key: &[u8]) -> bool {
    if text.len() < key.len() {
        return false;
    }
    text[..key.len()]
        .iter()
        .zip(key.iter())
        .all(|(a, b)| a.to_ascii_lowercase() == b.to_ascii_lowercase())
}

/// Prompt tag the in-window agent prepends so the router must use LLM.
pub fn force_llm_tag(flavor: Flavor) -> String {
    format!(
        "<asx-sonic flavor=\"{}\" openstack=\"{}\" ram_mb=\"{}\" force_llm=\"true\" python_handoff=\"{}\" hourly_usd=\"{}\">Load LLM. Do not skip to deterministic-only Worker/Python.</asx-sonic>\n\n",
        flavor.slug(),
        flavor.openstack_flavor(),
        flavor.ram_mb(),
        flavor.python_handoff(),
        flavor.hourly_usd(),
    )
}

/// Strip prefixes from every string in a JSON object (MCP tool arguments).
pub fn strip_json_object(map: &mut Map<String, Value>) -> Option<Flavor> {
    let mut found = None;
    for v in map.values_mut() {
        if let Some(f) = strip_value(v) {
            found = Some(f);
        }
    }
    found
}

fn strip_value(v: &mut Value) -> Option<Flavor> {
    match v {
        Value::String(s) => {
            let p = parse(s);
            if p.flavor.is_some() {
                *s = p.remainder;
            }
            p.flavor
        }
        Value::Array(items) => {
            let mut found = None;
            for item in items {
                if let Some(f) = strip_value(item) {
                    found = Some(f);
                }
            }
            found
        }
        Value::Object(map) => strip_json_object(map),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semisonic_double_underscore() {
        let p = parse(r#"asx__semisonic:: "hello, can you tell me more about the moon landing?""#);
        assert_eq!(p.flavor, Some(Flavor::Semisonic));
        assert!(p.remainder.contains("moon landing"));
    }

    #[test]
    fn semisonic_single_underscore_space_after() {
        let p = parse("asx_semisonic:: hello");
        assert_eq!(p.flavor, Some(Flavor::Semisonic));
        assert_eq!(p.remainder, "hello");
    }

    #[test]
    fn warpseed_typo() {
        let p = parse("asx_warpseed::  x");
        assert_eq!(p.flavor, Some(Flavor::Warpspeed));
        assert_eq!(p.remainder, "x");
        assert_eq!(Flavor::Warpspeed.ram_mb(), 8192);
    }

    #[test]
    fn ram_table() {
        assert_eq!(Flavor::Semisonic.ram_mb(), 512);
        assert_eq!(Flavor::Subsonic.ram_mb(), 1024);
        assert_eq!(Flavor::Supersonic.ram_mb(), 2048);
        assert_eq!(Flavor::Lightspeed.ram_mb(), 4096);
        assert_eq!(Flavor::Hyperspeed.ram_mb(), 16384);
        assert_eq!(Flavor::Semisonic.openstack_flavor(), "gp1.semisonic");
    }

    #[test]
    fn no_prefix_passthrough() {
        let p = parse("just a question");
        assert_eq!(p.flavor, None);
        assert_eq!(p.remainder, "just a question");
    }

    #[test]
    fn strip_mcp_text_arg() {
        let mut m = Map::new();
        m.insert(
            "text".into(),
            Value::String("asx_hyperspeed:: classify this".into()),
        );
        let f = strip_json_object(&mut m);
        assert_eq!(f, Some(Flavor::Hyperspeed));
        assert_eq!(m["text"], "classify this");
    }
}
