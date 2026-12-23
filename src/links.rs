const HOSTS: [&str; 3] = ["music.youtube.com", "www.youtube.com", "youtube.com"];
const SHORT_HOST: &str = "youtu.be";
const VIDEO_ID_LENGTH: usize = 11;
const CHANNEL_ID_LENGTH: usize = 24;
const LIST_ID_LENGTHS: std::ops::RangeInclusive<usize> = 2..=80;

#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    Song(String),
    Page(String),
}

pub fn song_url(video_id: &str) -> String {
    format!("https://music.youtube.com/watch?v={video_id}")
}

pub fn parse(text: &str) -> Option<Link> {
    let address = without_scheme(text.trim())?;
    let address = address.split('#').next()?;
    let (location, query) = address.split_once('?').unwrap_or((address, ""));
    let (host, path) = location.split_once('/')?;
    let path = path.strip_suffix('/').unwrap_or(path);
    if host.eq_ignore_ascii_case(SHORT_HOST) {
        return video(path);
    }
    if !HOSTS.iter().any(|known| host.eq_ignore_ascii_case(known)) {
        return None;
    }
    match path.split_once('/') {
        None if path == "watch" => match parameter(query, "v") {
            Some(id) => video(id),
            None => playlist(parameter(query, "list")?),
        },
        None if path == "playlist" => playlist(parameter(query, "list")?),
        Some(("channel", id)) => channel(id),
        Some(("browse", id)) => browse(id),
        _ => None,
    }
}

fn without_scheme(text: &str) -> Option<&str> {
    match text.split_once("://") {
        Some((scheme, rest)) if ["https", "http"].iter().any(|known| scheme.eq_ignore_ascii_case(known)) => Some(rest),
        Some((before, _)) if !before.contains(['/', '?', '#']) => None,
        _ => Some(text),
    }
}

fn parameter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(key, value)| (key == name && !value.is_empty()).then_some(value))
}

fn video(id: &str) -> Option<Link> {
    (id.len() == VIDEO_ID_LENGTH && plain(id)).then(|| Link::Song(id.to_owned()))
}

fn channel(id: &str) -> Option<Link> {
    (id.len() == CHANNEL_ID_LENGTH && id.starts_with("UC") && plain(id)).then(|| Link::Page(id.to_owned()))
}

fn playlist(id: &str) -> Option<Link> {
    let id = id.strip_prefix("VL").unwrap_or(id);
    listed(id).then(|| Link::Page(format!("VL{id}")))
}

fn browse(id: &str) -> Option<Link> {
    if id.starts_with("VL") {
        return playlist(id);
    }
    let collection = ["MPREb_", "MPSP"].iter().any(|kind| id.strip_prefix(kind).is_some_and(listed));
    if collection { Some(Link::Page(id.to_owned())) } else { channel(id) }
}

fn listed(id: &str) -> bool {
    LIST_ID_LENGTHS.contains(&id.len()) && plain(id)
}

fn plain(id: &str) -> bool {
    id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL: &str = "UCuAXFkgsw1L7xaCfnd5JJOw";

    fn song(id: &str) -> Option<Link> {
        Some(Link::Song(id.into()))
    }

    fn opens(id: &str) -> Option<Link> {
        Some(Link::Page(id.into()))
    }

    #[test]
    fn song_links_are_read_from_every_supported_host() {
        for text in [
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
            "http://youtube.com/watch?app=desktop&v=dQw4w9WgXcQ#comments",
            "HTTPS://Music.YouTube.com/watch?v=dQw4w9WgXcQ&si=a_b-c",
            "  youtu.be/dQw4w9WgXcQ?si=abc  ",
            "https://youtu.be/dQw4w9WgXcQ/",
            "music.youtube.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(parse(text), song("dQw4w9WgXcQ"), "{text}");
        }
        assert_eq!(parse(&song_url("a-b_c123456")), song("a-b_c123456"));
    }

    #[test]
    fn the_video_wins_over_the_list_it_was_shared_from() {
        assert_eq!(
            parse("https://music.youtube.com/watch?list=PLabc123&v=dQw4w9WgXcQ"),
            song("dQw4w9WgXcQ")
        );
        assert_eq!(parse("https://youtu.be/dQw4w9WgXcQ?list=PLabc123"), song("dQw4w9WgXcQ"));
        assert_eq!(parse("https://www.youtube.com/watch?list=PLabc123"), opens("VLPLabc123"));
    }

    #[test]
    fn lists_albums_and_channels_open_their_page() {
        assert_eq!(parse("https://www.youtube.com/playlist?list=PLabc-1_2&si=x"), opens("VLPLabc-1_2"));
        assert_eq!(parse("https://music.youtube.com/playlist?list=VLPLabc"), opens("VLPLabc"));
        assert_eq!(parse("https://music.youtube.com/browse/VLPLabc"), opens("VLPLabc"));
        assert_eq!(parse("https://music.youtube.com/browse/MPREb_abc123?si=x"), opens("MPREb_abc123"));
        for kind in ["browse", "channel"] {
            assert_eq!(parse(&format!("https://music.youtube.com/{kind}/{CHANNEL}")), opens(CHANNEL));
        }
    }

    #[test]
    fn anything_else_stays_a_search() {
        for text in [
            "",
            "daft punk",
            "youtube.com",
            "dQw4w9WgXcQ",
            "AC/DC: what?v=dQw4w9WgXcQ",
            "https://music.youtube.com/",
            "https://music.youtube.com/watch",
            "https://music.youtube.com/watch?v=short",
            "https://music.youtube.com/watch?v=dQw4w9WgXc%51",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ and more",
            "https://music.youtube.com/watch/extra?v=dQw4w9WgXcQ",
            "https://music.youtube.com/playlist?list=PL/../x",
            "https://music.youtube.com/browse/FEmusic_home",
            "https://music.youtube.com/browse/MPREb_",
            "https://music.youtube.com/channel/UCshort",
            "https://music.youtube.com/channel/UCuAXFkgsw1L7xaCfnd5JJOw/videos",
            "https://music.youtube.com.evil.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com@evil.com/watch?v=dQw4w9WgXcQ",
            "https://evil.com@music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com:8080/watch?v=dQw4w9WgXcQ",
            "https://evil.com/?u=https://youtu.be/dQw4w9WgXcQ",
            "https://evilyoutu.be/dQw4w9WgXcQ",
            "ftp://youtu.be/dQw4w9WgXcQ",
            "javascript://youtu.be/dQw4w9WgXcQ",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
