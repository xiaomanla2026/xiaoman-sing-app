//! 2026-12-22 Phase 3 · Batch 10b：歌名/歌手/歌词解析规则（移植 `src/lyricsMatch.ts` 与 `library.ts cleanTitle`）。
//! 正则逐条对照 TS（用 `regex` crate；JS 的 `.` 不匹配换行，这里输入都是 trim/单行文本）；少数 UTF-16 下标差异（emoji）忽略。

use std::sync::OnceLock;

use regex::Regex;

fn desc_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\s*[-－—–]\s*(?:《[^》]*》.*|[^-－—–]{0,40}(?:主题曲|插曲|片尾曲|片头曲|片尾|片头|推广曲|宣传曲|概念曲|人物曲|情感曲|定情曲|电视剧|电影|OST|原声).*)$").unwrap())
}

fn trail_paren_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s*[（(【\[]\s*[^）)】\]]*[）)】\]]\s*$").unwrap())
}

fn unwrap_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[《「『【\[（(]+(.+?)[》」』】\]）)]+$").unwrap())
}

fn inner_bracket_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[（(【\[《「『].*?[）)】\]》」』]").unwrap())
}

fn ws_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\s+").unwrap())
}

fn trim_syms_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[-_~·\s]+|[-_~·\s]+$").unwrap())
}

fn spaced_dash_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(.{1,48}?)\s+[-－—–]\s+(.+)$").unwrap())
}

fn stamp_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[(\d+):(\d+(?:\.\d+)?)\]").unwrap())
}

fn brackets_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\[[^\]]*\]").unwrap())
}

fn bad_title_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)伴奏|纯音乐|instrumental|karaoke|off\s*vocal|翻唱|cover\s*版|钢琴版|吉他版|片段|试听|铃声").unwrap())
}

fn track_no_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\d{1,3})(?:[.\-_、:：]\s*|\s+)(\S.*)$").unwrap())
}

const ROLE_CN: &str = "作词|作曲|编曲|制作人|制作|监制|出品人|出品|发行|混音|录混|录音|录音师|录音工程师|录音室|录音棚|混音师|混音助理|母带|母带工程师|母带制作|和声|和声编写|和音|和音编写|伴唱|合唱|重唱|领唱|童声|配唱|配唱制作人|人声|人声编辑|声音编辑|音频编辑|吉他|吉他手|贝斯|贝斯手|鼓|鼓手|键盘|钢琴|合成器|弦乐|弦乐编写|管弦乐|小提琴|中提琴|大提琴|小提琴独奏|大提琴独奏|笛|琵琶|古筝|二胡|唢呐|箫|演唱|原唱|翻唱|说唱|音乐总监|艺术总监|制作统筹|企划|宣传|总策划|总监制|词|曲|OP|SP|Rap|Vocoder|录音制作|录音助理|录音统筹|混音制作|母带处理|声音设计|音频工程师|声音工程师|后期制作|音乐编辑|母带棚|混音棚|联合发行|统筹";
// 2026-12-22：中文职务前可带的前缀（人声/鼓/录音/混音/音乐/制作…），覆盖「人声录音师：」「人声录音棚：」「鼓录音师：」「人声音频编辑：」这类职员表
const PREFIX_CN: &str = "人声|鼓|器乐|弦乐|管乐|木管|铜管|民乐|打击乐|吉他|贝斯|键盘|钢琴|合成器|和声|伴唱|合唱|主唱|领唱|配唱|录音|混音|母带|后期|音频|声音|音乐|制作|企划|宣传|发行|出品|视觉|封面|摄影|美术|设计|乐队|现场|弦乐组|管乐组|后期制作|音乐制作|制作公司";
const ROLE_EN: &str = r"Lyricist|Composer|Arranger|Producer|Produced\s+by|Mixed\s+by|Mastered\s+by|Mastering|Mixing|Written\s+by|Music\s+by|Lyrics?\s+by|Recorded\s+by|Recording|Studio|Vocals|Backing\s+Vocals|Chorus|Guitar|Bass|Drums|Keys|Strings|Program";
const SUFFIX: &str = r"(?:工程师|助理|师|制作人|编写|监制|总监|编辑|统筹)?";

fn credit_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        let pat = format!(r"(?i)^\s*(?:(?:{}\s*)?(?:{}){}|{})\s*[:：]", PREFIX_CN, ROLE_CN, SUFFIX, ROLE_EN);
        Regex::new(&pat).unwrap()
    })
}

fn role_only_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        let pat = format!(r"(?i)^(?:(?:{}\s*)?(?:{}){}|(?:{}){})$", PREFIX_CN, ROLE_CN, SUFFIX, r"Producer|Arranger|Composer|Lyricist|Mixer|Mastering", SUFFIX);
        Regex::new(&pat).unwrap()
    })
}

/// 版权/翻唱声明行（无冒号，也不是歌词正文；QQ 歌词常带「未经允许，不得翻唱」）。
fn notice_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\s*(?:未经允许|未经许可|版权所有|违者必究|禁止翻唱|不得翻唱|翻唱请联系|版权归)").unwrap())
}

/// 同 lyricsMatch.ts isCreditLine：制作名单行（冒号前是职务/乐器/演唱信息），或冒号前每段都是已知制作职务（多职务用 /、&、, 拼），或版权/翻唱声明行。
pub fn is_credit_line(words: &str) -> bool {
    let w = words;
    if notice_re().is_match(w) {
        return true;
    }
    if credit_re().is_match(w) {
        return true;
    }
    let head = match w.find([':', '：']) {
        Some(i) => &w[..i],
        None => return false,
    };
    // JS /^\s*([^:：]{1,80}?)\s*[:：]/：冒号前非贪心 1–80 字符 + 可选尾部空白；这里：冒号前文本 trim 后 1..=80 字符
    let h = head.trim();
    if h.is_empty() || h.chars().count() > 80 {
        return false;
    }
    let parts: Vec<&str> = h.split(['/', '／', '、', ',', '，', '&']).map(|x| x.trim()).filter(|x| !x.is_empty()).collect();
    !parts.is_empty() && parts.iter().all(|p| role_only_re().is_match(p))
}

/// 同 lyricsMatch.ts stripDescriptor：剥掉影视/主题曲等后缀与末尾括号注释。清空则返回原 trim 文本。
pub fn strip_descriptor(title: &str) -> String {
    let raw = title.trim();
    if raw.is_empty() {
        return String::new();
    }
    let s = desc_re().replace(raw, "").trim().to_string();
    let s2 = trail_paren_re().replace(&s, "").trim().to_string();
    if s2.is_empty() {
        raw.to_string()
    } else {
        s2
    }
}

/// 同 lyricsMatch.ts lyrBare：歌词搜索/比对的歌名归一化。
pub fn lyr_bare(v: &str) -> String {
    let t = v.trim();
    let unwrapped = unwrap_re().replace(t, "$1").to_string();
    let no_inner = inner_bracket_re().replace_all(&unwrapped, "").to_string();
    let stripped = strip_descriptor(&no_inner);
    let s = ws_re().replace_all(&stripped, " ").trim().to_string();
    let s = trim_syms_re().replace_all(&s, "").to_string();
    s.to_lowercase()
}

/// 同 lyricsMatch.ts parseArtistTitle：先剥影视后缀；优先带空格的 " - "；无空格取第一个不在 ASCII 字母/数字之间的连字符（A-Lin 不断开）；title 再 stripDescriptor。
pub fn parse_artist_title(raw: &str) -> (String, String) {
    let raw = raw.trim();
    if raw.is_empty() {
        return (String::new(), String::new());
    }
    let stripped = desc_re().replace(raw, "").trim().to_string();
    let s = if !stripped.is_empty() { stripped } else { raw.to_string() };
    let mut artist = String::new();
    let mut title = s.clone();
    if let Some(c) = spaced_dash_re().captures(&s) {
        artist = c.get(1).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
        title = c.get(2).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
    } else {
        let chars: Vec<char> = s.chars().collect();
        if chars.len() >= 3 {
            for i in 1..chars.len() - 1 {
                let ch = chars[i];
                if ch != '-' && ch != '－' && ch != '—' && ch != '–' {
                    continue;
                }
                let a = chars[i - 1];
                let b = chars[i + 1];
                if ch == '-' && a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric() {
                    continue;
                }
                let left: String = chars[..i].iter().collect();
                let right: String = chars[i + 1..].iter().collect();
                let l = left.trim();
                let r = right.trim();
                if !l.is_empty() && !r.is_empty() {
                    artist = l.to_string();
                    title = r.to_string();
                    break;
                }
            }
        }
    }
    let title = strip_descriptor(&title);
    (artist.trim().to_string(), title.trim().to_string())
}

/// 同 lyricsMatch.ts parseLrcLines：解析带时间轴的 LRC（丢空行/制作名单/命中 want 的「歌名 - 歌手」标题行，多时间戳展开，按时间稳定排序）。
pub fn parse_lrc_lines(text: &str, want: &str) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    for raw in body.lines() {
        let raw = raw.trim_end_matches('\r');
        let stamps: Vec<(i64, f64)> = stamp_re()
            .captures_iter(raw)
            .filter_map(|c| {
                let m = c.get(1)?.as_str().parse::<i64>().ok()?;
                let s = c.get(2)?.as_str().parse::<f64>().ok()?;
                Some((m, s))
            })
            .collect();
        let words = brackets_re().replace_all(raw, "").trim().to_string();
        if stamps.is_empty() || words.is_empty() {
            continue;
        }
        if is_credit_line(&words) {
            continue;
        }
        if !want.is_empty() && words.contains(" - ") && lyr_bare(&words).contains(want) {
            continue;
        }
        for (m, s) in stamps {
            let sec = (m as f64) * 60.0 + s;
            let start = (sec * 1000.0).round() / 1000.0;
            out.push((start, words.clone()));
        }
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// 同 lyricsMatch.ts acceptLyricCandidate：在线候选是否可采用（歌名匹配规则、跳过伴奏/纯音乐/翻唱版、有歌手必须匹配）。
pub fn accept_lyric_candidate(cand_title: &str, cand_artists: &[String], want: &str, artist: &str) -> bool {
    if want.is_empty() {
        return false;
    }
    if bad_title_re().is_match(cand_title) {
        return false;
    }
    let nm = lyr_bare(cand_title);
    if nm.is_empty() {
        return false;
    }
    let artist_trim = artist.trim();
    let title_ok = if !artist_trim.is_empty() {
        nm == want
            || (nm.contains(want) && want.chars().count() >= 2)
            || (want.contains(&nm) && nm.chars().count() >= 2)
    } else {
        nm == want
    };
    if !title_ok {
        return false;
    }
    if artist.trim().is_empty() {
        return true;
    }
    let a = artist_trim.to_lowercase();
    let names: Vec<String> = cand_artists.iter().map(|x| x.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    if names.is_empty() {
        return false;
    }
    names.iter().any(|s| s.contains(&a) || a.contains(s))
}

/// 同 library.ts cleanTitle：去掉开头的曲目编号（1–3 位数字 + 分隔符/空白）后 trim。
pub fn clean_title(raw: &str) -> String {
    let t = raw.trim();
    match track_no_re().captures(t) {
        Some(c) => c.get(2).map(|m| m.as_str().trim().to_string()).unwrap_or_else(|| t.to_string()),
        None => t.to_string(),
    }
}

/// 供测试/外部用：SUFFIX 常量只为文档对照保留。
#[allow(dead_code)]
const _SUFFIX_USED: &str = SUFFIX;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_descriptor_and_lyr_bare() {
        assert_eq!(strip_descriptor("玲珑 - 《醉玲珑》电视剧主题曲"), "玲珑");
        assert_eq!(strip_descriptor("玲珑（电视剧版）"), "玲珑");
        assert_eq!(strip_descriptor("  "), "");
        assert_eq!(strip_descriptor("A - B 主题曲（Live）"), "A");
        assert_eq!(strip_descriptor("A - B（Live）"), "A - B");
        // 整首被书名号包住 → 去壳；中间括号注释丢掉
        let b = lyr_bare("《玲珑》");
        assert_eq!(b, "玲珑");
        let b2 = lyr_bare("玲珑（电视剧版）");
        assert_eq!(b2, "玲珑");
        assert_eq!(lyr_bare("  给我一个理由忘记  "), "给我一个理由忘记");
        assert_eq!(lyr_bare("Hello - World"), "hello - world"); // stripDescriptor 不剥普通「- 后面」
        assert_eq!(lyr_bare(""), "");
    }

    #[test]
    fn parse_artist_title_cases() {
        assert_eq!(parse_artist_title("张靓颖 - 玲珑"), ("张靓颖".to_string(), "玲珑".to_string()));
        assert_eq!(parse_artist_title("A-Lin - 给我一个理由忘记"), ("A-Lin".to_string(), "给我一个理由忘记".to_string()));
        assert_eq!(parse_artist_title("张靓颖-玲珑"), ("张靓颖".to_string(), "玲珑".to_string()));
        assert_eq!(parse_artist_title("张靓颖－玲珑"), ("张靓颖".to_string(), "玲珑".to_string()));
        // A-Lin 词内连字符不断开
        assert_eq!(parse_artist_title("A-Lin"), (String::new(), "A-Lin".to_string()));
        assert_eq!(parse_artist_title("X-Men 2"), (String::new(), "X-Men 2".to_string()));
        // 先剥影视后缀 → 不能把「玲珑」当歌手
        let (ar, ti) = parse_artist_title("玲珑 - 《醉玲珑》电视剧主题曲");
        assert_eq!(ar, "");
        assert_eq!(ti, "玲珑");
        let (ar2, ti2) = parse_artist_title("张靓颖 - 玲珑 - 《醉玲珑》电视剧主题曲");
        assert_eq!((ar2.as_str(), ti2.as_str()), ("张靓颖", "玲珑"));
        assert_eq!(parse_artist_title("  "), (String::new(), String::new()));
        // 无空格中文连字符：取第一个产生非空左右的分隔
        let (a3, t3) = parse_artist_title("张杰-天下");
        assert_eq!((a3.as_str(), t3.as_str()), ("张杰", "天下"));
    }

    #[test]
    fn credit_lines_and_clean_title() {
        assert!(is_credit_line("作词：某某"));
        assert!(is_credit_line("作词: 某某"));
        assert!(is_credit_line("编曲/制作人：某某"));
        assert!(is_credit_line("Produced by: John"));
        assert!(is_credit_line("OP：公司"));
        // 2026-12-22：带前缀的职员表（《伴你月落星沉》QQ 歌词里的真实行）
        for s in ["人声录音师：倪涵文@Studio21A", "人声录音棚：Studio21A Beijing", "鼓录音师：多斯@Studio21A", "鼓录音棚：Studio21A Beijing", "人声音频编辑：倪涵文@Studio21A", "鼓音频编辑：多斯@Studio21A", "人声录音师: 张三", "混音工程师：李四", "音频编辑 / 混音：王五", "混音/母带棚：Studio21A Beijing", "音乐联合发行：华策音乐（天津）有限公司/北京潮石音乐科技有限公司", "音乐统筹：赵劼/李爽", "未经允许，不得翻唱"] {
            assert!(is_credit_line(s), "应判为制作信息行: {s}");
        }
        // 正常歌词不能被误杀
        for s in ["你说：我爱你", "我记得：那天", "治愈了我的灵魂", "人声：你听", "后来：我们", "设计：一场梦"] {
            // 「人声：你听」旧规则本来就判为制作信息（人声：），保持原行为；其余必须是正常歌词
            if s == "人声：你听" { continue; }
            assert!(!is_credit_line(s), "正常歌词被误判: {s}");
        }
        assert!(is_credit_line("演唱：张靓颖"));
        assert!(!is_credit_line("你说：我爱你"));
        assert!(!is_credit_line("作词人不是")); // 无冒号
        assert!(!is_credit_line("")); 
        assert_eq!(clean_title("01. 歌名"), "歌名");
        assert_eq!(clean_title("12 - 歌名"), "- 歌名"); // TS 正则：编号后空白直接接 \S.*（空格+连字符不剥编号分隔符外的内容）
        assert_eq!(clean_title("3、歌名"), "歌名");
        assert_eq!(clean_title("5 歌名"), "歌名");
        assert_eq!(clean_title("1234. 不是编号"), "1234. 不是编号");
        assert_eq!(clean_title("没有编号"), "没有编号");
        assert_eq!(clean_title("  "), "");
    }

    #[test]
    fn parse_lrc_expands_sorts_and_filters() {
        let lrc = "\u{feff}[ti:标题]\n[00:03]World\n[00:01.50]Hello\n作词：某某\n[00:02.00][00:04.00]重复\n[00:05.00]  \n[00:06.123]玲 - 珑\n";
        let out = parse_lrc_lines(lrc, "");
        let got: Vec<(f64, &str)> = out.iter().map(|(t, s)| (*t, s.as_str())).collect();
        assert_eq!(got, vec![(1.5, "Hello"), (2.0, "重复"), (3.0, "World"), (4.0, "重复"), (6.123, "玲 - 珑")]);
        // want：丢弃含 " - " 且 lyrBare 命中目标的行
        let out2 = parse_lrc_lines(lrc, "玲 - 珑");
        assert!(!out2.iter().any(|(_, s)| s == "玲 - 珑"));
        // 仅有制作名单 → 空
        assert!(parse_lrc_lines("[00:01.00]作曲：A\n[00:02.00]编曲：B", "").is_empty());
    }

    #[test]
    fn accept_lyric_candidate_cases() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        assert!(accept_lyric_candidate("玲珑", &s(&["张靓颖"]), "玲珑", "张靓颖"));
        assert!(accept_lyric_candidate("玲珑 (电视剧版)", &s(&["张靓颖"]), "玲珑", "张靓颖")); // 候选名带括号后缀
        assert!(accept_lyric_candidate("玲珑", &s(&["张靓颖", "陈奕迅"]), "玲珑", "陈奕迅")); // 歌手只写其中一位
        assert!(accept_lyric_candidate("玲珑", &s(&["张靓颖"]), "玲珑", "")); // 没歌手只认归一化后完全同名
        assert!(!accept_lyric_candidate("玲珑", &s(&["别人"]), "玲珑", "张靓颖"));
        assert!(!accept_lyric_candidate("玲珑", &s(&[]), "玲珑", "张靓颖")); // 候选歌手为空不通过
        assert!(accept_lyric_candidate("玲珑 (电视剧版)", &s(&["张靓颖"]), "玲珑", "")); // lyrBare 去掉中间括号注释后完全同名 → 可用
        assert!(!accept_lyric_candidate("玲珑 伴奏", &s(&["张靓颖"]), "玲珑", "张靓颖"));
        assert!(!accept_lyric_candidate("Instrumental Version", &s(&["x"]), "玲珑", ""));
        assert!(!accept_lyric_candidate("别的歌", &s(&["张靓颖"]), "玲珑", "张靓颖"));
        assert!(!accept_lyric_candidate("玲珑", &s(&["张靓颖"]), "", "张靓颖"));
    }
}
