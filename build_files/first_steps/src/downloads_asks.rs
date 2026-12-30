// Several requests to the engine for one press: as many links as were pasted,
// although one request takes a part of them.

use crate::downloads_client::ask_waiting;
use serde_json::{Value, json};
use std::time::Duration;
use sterenn_apps::downloads_list::MOST_LINKS;

/// Why links did not come: the engine answered, and did not take a torrent
pub const REFUSED: &str = "refused";

/// The requests that add downloads, one after the other. The links that did
/// not come, and why when it is not for want of room: the engine did not
/// answer or did not take a torrent, and nothing more is asked of it
pub async fn add_all(requests: Vec<Value>, most: Duration) -> (Vec<String>, Option<String>) {
    let (mut left, mut failed) = (Vec::new(), None);
    for request in requests {
        let mut aside = request["links"].clone();
        if aside.is_null() {
            aside = json!([request["link"]]);
        }
        if failed.is_none() {
            let torrent = request["do"] == "add_torrent";
            match ask_waiting(request, most).await {
                // (it forgets after a while what it looked at)
                Ok(answer) if torrent && answer["ok"] != true => {
                    failed = Some(REFUSED.to_owned());
                }
                Ok(mut answer) => aside = answer["left"].take(),
                Err(error) => failed = Some(error),
            }
        }
        let aside = aside.as_array().into_iter().flatten();
        left.extend(aside.filter_map(Value::as_str).map(str::to_owned));
    }
    (left, failed)
}

/// A request for as many links as there are, a part of them at a time, and the
/// answers as one
pub async fn ask_links(request: Value, most: Duration) -> Result<Value, String> {
    let mut all = json!({});
    for part in parts(&request) {
        join(&mut all, ask_waiting(part, most).await?);
    }
    Ok(all)
}

/// The same request for `MOST_LINKS` of its links, then for the next ones
pub fn parts(request: &Value) -> Vec<Value> {
    // (torrents: files of this computer beside the links)
    let lists = ["links", "files"].map(|key| (key, request[key].as_array()));
    let most = |(_, list): &(_, Option<&Vec<Value>>)| list.map_or(0, Vec::len);
    let parts = lists.iter().map(most).max().unwrap_or(0);
    (0..parts.div_ceil(MOST_LINKS).max(1))
        .map(|at| {
            let mut part = request.clone();
            for (key, list) in &lists {
                if let Some(list) = list {
                    let next = list.iter().skip(at * MOST_LINKS);
                    part[key] = next.take(MOST_LINKS).cloned().collect();
                }
            }
            part
        })
        .collect()
}

/// The lists of the next answer after those of the ones before
fn join(all: &mut Value, next: Value) {
    let Value::Object(next) = next else {
        return;
    };
    for (key, value) in next {
        match (all[&key].as_array_mut(), value) {
            (Some(list), Value::Array(more)) => list.extend(more),
            (_, value) => all[&key] = value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_links_go_in_several_requests() {
        let links: Vec<usize> = (0..120).collect();
        let request = json!({ "do": "torrent", "links": links, "files": ["/a.torrent"] });
        let parts = parts(&request);
        let sizes: Vec<_> = parts
            .iter()
            .map(|part| {
                let size = |key: &str| part[key].as_array().unwrap().len();
                (size("links"), size("files"))
            })
            .collect();
        assert_eq!(sizes, [(50, 1), (50, 0), (20, 0)]);
        assert!(parts.iter().all(|part| part["do"] == "torrent"));
        // Their answers, as one
        let mut all = json!({});
        for part in &parts {
            let torrents = &part["links"];
            join(
                &mut all,
                json!({ "ok": true, "torrents": torrents, "files": part["files"] }),
            );
        }
        let files = json!(["/a.torrent"]);
        assert_eq!(
            all,
            json!({ "ok": true, "torrents": links, "files": files })
        );
        // None, or few: one request
        let few = json!({ "do": "look", "links": [1, 2] });
        assert_eq!(super::parts(&few), [few]);
        let other = json!({ "do": "clear" });
        assert_eq!(super::parts(&other), [other]);
    }
}
