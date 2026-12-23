// What a linked computer says that root reads: a signed answer to a
// child's request (family_answers.rs), and what each computer says of
// itself while the two are linked (family_pairing.rs). The words only,
// each of them checked: the callers check the keys and the signature.

use serde_json::Value;

use crate::parental_links::{self, VERSION};
use crate::parental_requests::{Answer, Item, Kind, clean_name, valid_id};

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes of a text in hex, two digits each
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The same, for a key or a signature: N bytes, or None
pub fn unhex_exact<const N: usize>(text: &str) -> Option<[u8; N]> {
    unhex(text)?.try_into().ok()
}

/// An answer's words: whose request, what for, and the answer
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub user: String,
    pub item: Item,
    pub answer: Answer,
}

impl Words {
    /// None when they are no answer to a request (time is never given for
    /// good)
    pub fn new(user: &str, kind: &str, name: &str, answer: &str) -> Option<Words> {
        let item = Item::new(kind, name)?;
        let answer = Answer::parse(answer)?;
        if !crate::parental_rules::valid_user(user)
            || (item.kind == Kind::Time && answer == Answer::Always)
        {
            return None;
        }
        Some(Words {
            user: user.to_owned(),
            item,
            answer,
        })
    }
}

/// A file of the inbox: an answer, and the computer it came through
#[derive(Clone, Debug, PartialEq)]
pub struct Received {
    /// The link id that the link service checked
    pub peer: String,
    /// What was signed, as it came, and the signature
    pub body: String,
    pub signature: [u8; 64],
    pub from: String,
    pub to: String,
    /// The request's id
    pub id: String,
    pub words: Words,
    /// The parent's first name
    pub by: String,
    /// When it was given (seconds since 1970, on that computer's clock)
    pub unix: u64,
}

impl Received {
    /// Err says what is wrong with it
    pub fn from_json(text: &str) -> Result<Received, &'static str> {
        let file: Value = serde_json::from_str(text).map_err(|_| "not JSON")?;
        let body = file["signed"]["body"].as_str().ok_or("no body")?;
        let signature = file["signed"]["sig"]
            .as_str()
            .and_then(unhex_exact::<64>)
            .ok_or("no signature")?;
        let value: Value = serde_json::from_str(body).map_err(|_| "body not JSON")?;
        if value["v"].as_u64() != Some(VERSION) {
            return Err("another version");
        }
        let text = |key: &str| value[key].as_str().unwrap_or_default();
        Ok(Received {
            peer: file["peer"].as_str().unwrap_or_default().to_owned(),
            body: body.to_owned(),
            signature,
            from: text("from").to_owned(),
            to: text("to").to_owned(),
            id: Some(text("id"))
                .filter(|id| valid_id(id))
                .ok_or("no request id")?
                .to_owned(),
            words: Words::new(text("user"), text("kind"), text("name"), text("answer"))
                .ok_or("not an answer")?,
            by: clean_name(text("by")).ok_or("no name")?,
            unix: value["unix"].as_u64().ok_or("no time")?,
        })
    }
}

/// What a computer says of itself while linking
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    pub id: String,
    pub name: String,
    pub link_key: String,
    pub answer_key: String,
}

impl About {
    pub fn from_json(text: &str) -> Option<About> {
        let value: Value = serde_json::from_str(text).ok()?;
        let text = |key: &str| value[key].as_str();
        let key = |name: &str| {
            text(name)
                .filter(|key| parental_links::valid_key(key))
                .map(str::to_owned)
        };
        Some(About {
            id: text("id").filter(|id| valid_id(id))?.to_owned(),
            name: clean_name(text("name")?)?,
            link_key: key("link_key")?,
            answer_key: key("answer_key")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hex_goes_both_ways() {
        assert_eq!(hex(&[0, 0xab, 0xff]), "00abff");
        assert_eq!(unhex("00abff"), Some(vec![0, 0xab, 0xff]));
        assert_eq!(unhex(""), Some(Vec::new()));
        for wrong in ["0", "0g", "+1", "é", "ab c"] {
            assert_eq!(unhex(wrong), None, "{wrong}");
        }
        assert_eq!(unhex_exact::<2>("0102"), Some([1, 2]));
        assert_eq!(unhex_exact::<2>("01"), None);
        assert_eq!(unhex_exact::<2>("010203"), None);
    }

    fn body() -> Value {
        json!({
            "v": VERSION, "from": "0123456789abcdef", "to": "fedcba9876543210",
            "id": "aaaaaaaaaaaaaaaa", "user": "lea", "kind": "site",
            "name": "scratch.mit.edu", "answer": "always", "by": "Marie", "unix": 1000,
        })
    }

    fn file(body: &Value) -> String {
        json!({
            "peer": "0123456789abcdef",
            "signed": {"body": body.to_string(), "sig": "07".repeat(64)},
        })
        .to_string()
    }

    #[test]
    fn an_answer_is_read_with_what_was_signed() {
        let received = Received::from_json(&file(&body())).unwrap();
        assert_eq!(received.body, body().to_string());
        assert_eq!(received.signature, [7; 64]);
        assert_eq!(received.peer, received.from);
        assert_eq!(received.to, "fedcba9876543210");
        assert_eq!(received.id, "aaaaaaaaaaaaaaaa");
        assert_eq!((received.by.as_str(), received.unix), ("Marie", 1000));
        assert_eq!(
            received.words,
            Words {
                user: "lea".into(),
                item: Item::new("site", "scratch.mit.edu").unwrap(),
                answer: Answer::Always,
            }
        );
    }

    #[test]
    fn an_answer_that_is_not_one_says_why() {
        for (field, value, why) in [
            ("v", json!(VERSION + 1), "another version"),
            ("id", json!("../x"), "no request id"),
            ("user", json!("../lea"), "not an answer"),
            ("kind", json!("time"), "not an answer"),
            ("answer", json!("perhaps"), "not an answer"),
            ("by", json!(""), "no name"),
            ("unix", json!("now"), "no time"),
        ] {
            let mut wrong = body();
            wrong[field] = value;
            assert_eq!(Received::from_json(&file(&wrong)), Err(why), "{field}");
        }
        assert_eq!(Received::from_json("{"), Err("not JSON"));
        assert_eq!(Received::from_json("{}"), Err("no body"));
        let unsigned = json!({"signed": {"body": "{}", "sig": "07"}}).to_string();
        assert_eq!(Received::from_json(&unsigned), Err("no signature"));
        let odd = json!({"signed": {"body": "{", "sig": "07".repeat(64)}}).to_string();
        assert_eq!(Received::from_json(&odd), Err("body not JSON"));
    }

    #[test]
    fn time_is_given_for_today_only() {
        assert!(Words::new("lea", "time", "30", "today").is_some());
        assert!(Words::new("lea", "time", "30", "always").is_none());
        assert!(Words::new("lea", "time", "3", "today").is_none());
    }

    #[test]
    fn what_a_computer_says_of_itself_is_checked() {
        let good = json!({
            "id": "0123456789abcdef", "name": "Office",
            "link_key": "ab".repeat(32), "answer_key": "cd".repeat(32),
        });
        let about = About::from_json(&good.to_string()).unwrap();
        assert_eq!((about.name.as_str(), about.id.len()), ("Office", 16));
        assert_eq!(about.link_key, "ab".repeat(32));
        assert_eq!(about.answer_key, "cd".repeat(32));
        for (field, value) in [
            ("id", json!("../../etc")),
            ("name", json!("")),
            ("link_key", json!("zz")),
            ("answer_key", json!("00".repeat(31))),
        ] {
            let mut wrong = good.clone();
            wrong[field] = value;
            assert_eq!(About::from_json(&wrong.to_string()), None, "{field}");
        }
        assert_eq!(About::from_json("[]"), None);
    }
}
