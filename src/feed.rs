use anyhow::{Context, Result, bail, ensure};
use chrono::DateTime;
use roxmltree::{Document, Node};
use std::process::Command;
use url::Url;

const ATOM: &str = "http://www.w3.org/2005/Atom";
const YOUTUBE: &str = "http://www.youtube.com/xml/schemas/2015";

pub struct Feed {
    pub name: String,
    pub videos: Vec<Entry>,
}

pub struct Entry {
    pub id: String,
    pub title: String,
    pub published: i64,
    pub short: bool,
}

fn valid_id(value: &str, size: usize) -> bool {
    value.len() == size
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
}

fn youtube_url(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && matches!(
            url.host_str(),
            Some("youtube.com" | "www.youtube.com" | "m.youtube.com")
        ))
    .then_some(url)
}

pub fn channel_id(input: &str) -> Result<String> {
    let input = input.trim();
    let id = if input.starts_with("UC") {
        input.to_owned()
    } else {
        youtube_url(input)
            .and_then(|url| {
                url.path()
                    .strip_prefix("/channel/")
                    .map(|part| part.trim_end_matches('/').to_owned())
            })
            .unwrap_or_default()
    };
    ensure!(
        id.starts_with("UC") && valid_id(&id, 24),
        "Enter a UC… ID or a YouTube /channel/… link"
    );
    Ok(id)
}

pub fn video_id(input: &str) -> Result<String> {
    let id = (|| {
        let url = Url::parse(input.trim()).ok()?;
        if !matches!(url.scheme(), "https" | "http") {
            return None;
        }
        let path = url.path().trim_end_matches('/');
        if url.host_str() == Some("youtu.be") {
            return path.strip_prefix('/').map(str::to_owned);
        }
        youtube_url(input.trim())?;
        if path == "/watch" {
            return url
                .query_pairs()
                .find(|(key, _)| key == "v")
                .map(|(_, value)| value.into_owned());
        }
        ["/shorts/", "/live/"]
            .iter()
            .find_map(|prefix| path.strip_prefix(prefix))
            .map(str::to_owned)
    })();
    id.filter(|id| valid_id(id, 11))
        .context("Paste a link to a single YouTube video")
}

pub fn fetch(id: &str) -> Result<Feed> {
    let url = format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}");
    let response = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "20",
        ])
        .arg(url)
        .output()
        .context("Could not start curl")?;
    if !response.status.success() {
        bail!("{}", String::from_utf8_lossy(&response.stderr).trim());
    }
    parse(std::str::from_utf8(&response.stdout)?)
}

fn text<'a>(node: Node<'a, '_>, namespace: &str, tag: &str) -> Option<&'a str> {
    node.children()
        .find(|child| child.has_tag_name((namespace, tag)))?
        .text()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn parse(xml: &str) -> Result<Feed> {
    let document = Document::parse(xml).context("Feed XML non valido")?;
    let root = document.root_element();
    ensure!(
        root.has_tag_name((ATOM, "feed")),
        "Expected an Atom feed"
    );
    let name = text(root, ATOM, "title")
        .context("Missing channel name")?
        .into();
    let videos = root
        .children()
        .filter(|entry| entry.has_tag_name((ATOM, "entry")))
        .filter_map(|entry| {
            let id = text(entry, YOUTUBE, "videoId")?;
            if !valid_id(id, 11) {
                return None;
            }
            let title = text(entry, ATOM, "title")?.into();
            let published = DateTime::parse_from_rfc3339(text(entry, ATOM, "published")?)
                .ok()?
                .timestamp();
            let short = entry.children().any(|link| {
                link.has_tag_name((ATOM, "link"))
                    && link.attribute("rel").unwrap_or("alternate") == "alternate"
                    && link
                        .attribute("href")
                        .and_then(youtube_url)
                        .is_some_and(|url| {
                            url.path().trim_end_matches('/') == format!("/shorts/{id}")
                        })
            });
            Some(Entry {
                id: id.into(),
                title,
                published,
                short,
            })
        })
        .collect();
    Ok(Feed { name, videos })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_single_video_links() -> Result<()> {
        for url in [
            "https://www.youtube.com/watch?v=DTi8wZ1a1TA&list=PLabc",
            "https://youtu.be/DTi8wZ1a1TA?t=5",
            "https://m.youtube.com/shorts/DTi8wZ1a1TA",
            "https://youtube.com/live/DTi8wZ1a1TA",
        ] {
            assert_eq!(video_id(url)?, "DTi8wZ1a1TA");
        }
        assert!(video_id("https://youtube.com/playlist?list=PLabc").is_err());
        assert!(video_id("https://www.youtube.com.example.org/watch?v=DTi8wZ1a1TA").is_err());
        Ok(())
    }

    #[test]
    fn reads_names_and_identifies_shorts_from_the_alternate_link() -> Result<()> {
        let feed = parse(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"
            xmlns:yt="http://www.youtube.com/xml/schemas/2015">
            <title>Nome &amp; canale</title><entry>
            <yt:videoId>SiuemYjOTX4</yt:videoId><title>Titolo</title>
            <published>2026-11-25T19:15:24+00:00</published>
            <link rel="alternate" href="https://www.youtube.com/shorts/SiuemYjOTX4"/>
            </entry></feed>"#,
        )?;
        assert_eq!(feed.name, "Nome & canale");
        assert_eq!(feed.videos.len(), 1);
        assert!(feed.videos[0].short);
        Ok(())
    }
}
