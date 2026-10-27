//! An asset's bytes as a video player reads them: in blocks of [`BLOCK`] bytes, each fetched from
//! the API once and kept, the player's parts cut from them. WebKit's player reads a video's
//! structure in pieces of a few bytes (8, 4, 24…), one after another; asked of the API each, every
//! piece took a round trip of 300 to 500 ms, and a video a thousand of them, minutes before its
//! first frame. Read here, a thousand pieces of the first megabyte are one request.
//!
//!   the player asks bytes=0-7, 8-15, 16-39, …  → the API is asked bytes=0-1048575 once
//!   the player asks bytes=1048570-1048579      → the second block too: 2 requests in all
//!
//! An asset's bytes never change, so a block is never stale; at most [`KEEP_AT_MOST`] are kept,
//! the oldest forgotten first.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex};

use futures_util::future::try_join_all;
use tokio::sync::OnceCell;

use super::Error;
use crate::cloud::Fetched;

/// How many bytes a block holds: 1 MiB, a few frames of a phone's video, read in one request.
pub const BLOCK: u64 = 1024 * 1024;

/// How many blocks are kept, of every asset together: 96, so 96 MiB at most.
const KEEP_AT_MOST: usize = 96;

/// The part of a file a `Range` header asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// From a byte on, to another (both included), or to the end: "bytes=0-7", "bytes=500-".
    From(u64, Option<u64>),
    /// The last so many bytes: "bytes=-500".
    Last(u64),
}

/// The part `range` asks; `None` for one this doesn't read: several parts, or garbled, which go
/// to the API as they are.
///
/// | range          | asked                    |
/// | -------------- | ------------------------ |
/// | "bytes=0-7"    | From(0, Some(7))         |
/// | "bytes=500-"   | From(500, None)          |
/// | "bytes=-500"   | Last(500)                |
/// | "bytes=0-1,4-" | none (several parts)     |
/// | "bytes=9-2"    | none (ends before start) |
/// | "items=0-7"    | none                     |
pub fn asked(range: &str) -> Option<Asked> {
    let spec = range.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    let (start, end) = (start.trim(), end.trim());

    // "-500": the last 500 bytes; none of a file is no part.
    if start.is_empty() {
        let count: u64 = end.parse().ok()?;
        return (count > 0).then_some(Asked::Last(count));
    }

    // "500-" to the end, or "0-7", which can't end before it starts.
    let start: u64 = start.parse().ok()?;
    if end.is_empty() {
        return Some(Asked::From(start, None));
    }
    let end: u64 = end.parse().ok()?;
    (end >= start).then_some(Asked::From(start, Some(end)))
}

/// The first and last bytes (both included) `asked` covers of a file of `total` bytes, an end
/// past the file's cut to its last; `None` for a part starting past it, or an empty file.
///
/// | asked             | total | span        |
/// | ----------------- | ----- | ----------- |
/// | From(0, Some(7))  | 100   | (0, 7)      |
/// | From(90, Some(500)) | 100 | (90, 99)    |
/// | From(90, None)    | 100   | (90, 99)    |
/// | Last(10)          | 100   | (90, 99)    |
/// | Last(500)         | 100   | (0, 99)     |
/// | From(100, None)   | 100   | none        |
pub fn span(asked: Asked, total: u64) -> Option<(u64, u64)> {
    let last = total.checked_sub(1)?;
    match asked {
        Asked::From(start, _) if start > last => None,
        Asked::From(start, end) => Some((start, end.map_or(last, |end| end.min(last)))),
        Asked::Last(count) => Some((total.saturating_sub(count), last)),
    }
}

/// The size of the whole file a part's `Content-Range` names: "bytes 0-9/100" → 100; `None` when
/// it names none ("bytes 0-9/*").
pub fn total_of(content_range: &str) -> Option<u64> {
    content_range.rsplit_once('/')?.1.trim().parse().ok()
}

/// The `Range` asking for block `index`: 0 → "bytes=0-1048575", 1 → "bytes=1048576-2097151".
fn block_range(index: u64) -> String {
    let from = index * BLOCK;
    format!("bytes={from}-{}", from + BLOCK - 1)
}

/// A block of an asset, and what the API said of the whole file with it.
struct Block {
    bytes: Vec<u8>,
    total: u64,
    mime: Option<String>,
}

/// An asset and the place of one of its blocks: ("0192f3a1-…", 3) is its fourth megabyte.
type Key = (String, u64);

/// The blocks read so far, shared by every request of the window's.
#[derive(Default)]
pub struct Blocks {
    held: Mutex<Held>,
}

/// Each block's cell (filled once, by whichever request asks first; the others wait for it), and
/// the order they were first asked in, to forget the oldest.
#[derive(Default)]
struct Held {
    cells: HashMap<Key, Arc<OnceCell<Arc<Block>>>>,
    order: VecDeque<Key>,
}

impl Blocks {
    /// The part `range` asks of the asset `id`, cut from its blocks, fetching with `fetch` (which
    /// asks the API for a `Range` of the asset) those not read yet: 206 with the part's
    /// `Content-Range`, or 416 for a part past the file's end. A range this doesn't read goes to
    /// `fetch` as it is.
    pub async fn read<F, Fut>(&self, id: &str, range: &str, fetch: F) -> Result<Fetched, Error>
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<Fetched, Error>>,
    {
        let Some(asked) = asked(range) else {
            return fetch(range.to_string()).await;
        };

        // The block the part starts in, which says how large the file is; the first for a part
        // counted from the end, whose start isn't known until then.
        let opening = match asked {
            Asked::From(start, _) => start / BLOCK,
            Asked::Last(_) => 0,
        };
        let first = self.block(id, opening, &fetch).await?;
        let total = first.total;
        let Some((start, end)) = span(asked, total) else {
            return Ok(Fetched {
                status: 416,
                mime: None,
                content_range: Some(format!("bytes */{total}")),
                bytes: Vec::new(),
            });
        };

        // Every block the part covers, the missing ones fetched at once: bytes 1048570-1048579
        // cover blocks 0 and 1.
        let indices = (start / BLOCK)..=(end / BLOCK);
        let blocks =
            try_join_all(indices.clone().map(|index| self.block(id, index, &fetch))).await?;

        // The part, cut from them in order.
        let mut bytes = Vec::with_capacity(usize::try_from(end - start + 1).unwrap_or(0));
        for (index, block) in indices.zip(&blocks) {
            bytes.extend_from_slice(cut(block, index, start, end)?);
        }
        Ok(Fetched {
            status: 206,
            mime: first.mime.clone(),
            content_range: Some(format!("bytes {start}-{end}/{total}")),
            bytes,
        })
    }

    /// Block `index` of the asset `id`: kept, or fetched now. Asked again while it is fetched, it
    /// waits for that one fetch; a fetch that fails keeps nothing, so the next asks again.
    async fn block<F, Fut>(&self, id: &str, index: u64, fetch: &F) -> Result<Arc<Block>, Error>
    where
        F: Fn(String) -> Fut,
        Fut: Future<Output = Result<Fetched, Error>>,
    {
        let cell = self.cell(id, index);
        let block = cell
            .get_or_try_init(|| async { block_of(fetch(block_range(index)).await?, index) })
            .await?;
        Ok(block.clone())
    }

    /// The cell of block `index` of the asset `id`, made when first asked; past
    /// [`KEEP_AT_MOST`], the oldest cells are forgotten (a request still reading one keeps it
    /// until it is done).
    fn cell(&self, id: &str, index: u64) -> Arc<OnceCell<Arc<Block>>> {
        // A poisoned lock still holds whole maps: each change to them is one call.
        let mut held = self
            .held
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = (id.to_string(), index);
        if let Some(cell) = held.cells.get(&key) {
            return cell.clone();
        }
        let cell = Arc::new(OnceCell::new());
        held.cells.insert(key.clone(), cell.clone());
        held.order.push_back(key);
        while held.order.len() > KEEP_AT_MOST {
            if let Some(oldest) = held.order.pop_front() {
                held.cells.remove(&oldest);
            }
        }
        cell
    }
}

/// Block `index` as the API answered it: the part asked (206, its `Content-Range` saying the
/// file's size), or the whole file (200: one the API sends whole), the block cut from it.
fn block_of(fetched: Fetched, index: u64) -> Result<Arc<Block>, Error> {
    match fetched.status {
        206 => {
            let total = fetched
                .content_range
                .as_deref()
                .and_then(total_of)
                .ok_or_else(|| Error("the API sent a part of the file without its size".into()))?;
            Ok(Arc::new(Block {
                bytes: fetched.bytes,
                total,
                mime: fetched.mime,
            }))
        }
        200 => {
            // A 2.5 MiB file sent whole, block 2: bytes 2097152 to its end.
            let total = fetched.bytes.len() as u64;
            let from = usize::try_from((index * BLOCK).min(total)).unwrap_or(0);
            let to = usize::try_from((index * BLOCK + BLOCK).min(total)).unwrap_or(0);
            let bytes = fetched.bytes.get(from..to).unwrap_or_default().to_vec();
            Ok(Arc::new(Block {
                bytes,
                total,
                mime: fetched.mime,
            }))
        }
        status => Err(Error(format!(
            "the API answered {status} for a part of the file"
        ))),
    }
}

/// What of `block` (number `index`) lies between `start` and `end`, both included: of block 0,
/// bytes 1048570-1048579 keep its last 6 bytes; of block 1, its first 4. An error, never a
/// panic, for a block shorter than the API said.
fn cut(block: &Block, index: u64, start: u64, end: u64) -> Result<&[u8], Error> {
    let from = index * BLOCK;
    let within_start = usize::try_from(start.max(from) - from).unwrap_or(usize::MAX);
    let within_end = usize::try_from(end + 1 - from)
        .unwrap_or(usize::MAX)
        .min(block.bytes.len());
    block
        .bytes
        .get(within_start..within_end)
        .ok_or_else(|| Error("the API sent a part of the file shorter than asked".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn reads_the_part_a_range_asks() {
        assert_eq!(asked("bytes=0-7"), Some(Asked::From(0, Some(7))));
        assert_eq!(asked(" bytes=500- "), Some(Asked::From(500, None)));
        assert_eq!(asked("bytes=-500"), Some(Asked::Last(500)));
        assert_eq!(asked("bytes=0-1,4-"), None);
        assert_eq!(asked("bytes=9-2"), None);
        assert_eq!(asked("bytes=-0"), None);
        assert_eq!(asked("items=0-7"), None);
        assert_eq!(asked("bytes=a-7"), None);
    }

    #[test]
    fn spans_a_part_within_the_file() {
        assert_eq!(span(Asked::From(0, Some(7)), 100), Some((0, 7)));
        assert_eq!(span(Asked::From(90, Some(500)), 100), Some((90, 99)));
        assert_eq!(span(Asked::From(90, None), 100), Some((90, 99)));
        assert_eq!(span(Asked::Last(10), 100), Some((90, 99)));
        assert_eq!(span(Asked::Last(500), 100), Some((0, 99)));
        assert_eq!(span(Asked::From(100, None), 100), None);
        assert_eq!(span(Asked::From(0, None), 0), None);
    }

    #[test]
    fn reads_the_files_size_from_a_parts_range() {
        assert_eq!(total_of("bytes 0-9/100"), Some(100));
        assert_eq!(total_of("bytes 0-9/*"), None);
        assert_eq!(block_range(1), "bytes=1048576-2097151");
    }

    /// A file of `size` bytes, each its place's remainder by 251, so every part is told apart.
    fn file(size: u64) -> Vec<u8> {
        (0..size).map(|at| (at % 251) as u8).collect()
    }

    /// The API, as far as these tests need it: `file`'s part a range asks, counting the requests.
    struct Api {
        file: Vec<u8>,
        asked: AtomicUsize,
    }

    impl Api {
        fn new(size: u64) -> Self {
            Self {
                file: file(size),
                asked: AtomicUsize::new(0),
            }
        }

        async fn fetch(&self, range: String) -> Result<Fetched, Error> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            let total = self.file.len() as u64;
            let (start, end) = asked(&range)
                .and_then(|part| span(part, total))
                .ok_or_else(|| Error(format!("unreadable {range}")))?;
            Ok(Fetched {
                status: 206,
                mime: Some("video/mp4".into()),
                content_range: Some(format!("bytes {start}-{end}/{total}")),
                bytes: self.file[start as usize..=end as usize].to_vec(),
            })
        }

        fn requests(&self) -> usize {
            self.asked.load(Ordering::SeqCst)
        }
    }

    /// The part `range` asks of the asset `id`, read through `blocks` from `api`.
    async fn part(blocks: &Blocks, api: &Api, id: &str, range: &str) -> Fetched {
        blocks.read(id, range, |r| api.fetch(r)).await.unwrap()
    }

    // A 3.5 MiB video: the player reads its first megabyte's structure in a hundred small pieces,
    // which the API is asked for once.
    #[tokio::test]
    async fn answers_many_small_parts_from_one_request() {
        let api = Api::new(3 * BLOCK + BLOCK / 2);
        let blocks = Blocks::default();
        for at in (0..800).step_by(8) {
            let read = part(&blocks, &api, "v", &format!("bytes={at}-{}", at + 7)).await;
            assert_eq!(read.status, 206);
            assert_eq!(read.bytes, api.file[at..at + 8]);
            assert_eq!(
                read.content_range.as_deref(),
                Some(format!("bytes {at}-{}/{}", at + 7, 3 * BLOCK + BLOCK / 2).as_str())
            );
        }
        assert_eq!(api.requests(), 1);
    }

    #[tokio::test]
    async fn joins_a_part_across_two_blocks() {
        let api = Api::new(3 * BLOCK);
        let blocks = Blocks::default();
        let start = BLOCK - 6;
        let read = part(&blocks, &api, "v", &format!("bytes={start}-{}", start + 9)).await;
        assert_eq!(read.bytes, api.file[start as usize..start as usize + 10]);
        assert_eq!(api.requests(), 2);
    }

    #[tokio::test]
    async fn reads_to_the_end_and_from_the_end() {
        let api = Api::new(2 * BLOCK + 100);
        let total = api.file.len();
        let blocks = Blocks::default();

        let rest = part(&blocks, &api, "v", &format!("bytes={}-", BLOCK + 50)).await;
        assert_eq!(rest.bytes, api.file[BLOCK as usize + 50..]);

        let tail = part(&blocks, &api, "v", "bytes=-10").await;
        assert_eq!(tail.bytes, api.file[total - 10..]);
        assert_eq!(
            tail.content_range.as_deref(),
            Some(format!("bytes {}-{}/{total}", total - 10, total - 1).as_str())
        );
    }

    // A 100-byte file: a part from byte 200 starts in its first block, which says it ends at 99.
    #[tokio::test]
    async fn refuses_a_part_past_the_end() {
        let api = Api::new(100);
        let blocks = Blocks::default();
        let past = part(&blocks, &api, "v", "bytes=200-").await;
        assert_eq!(past.status, 416);
        assert_eq!(past.content_range.as_deref(), Some("bytes */100"));
        assert!(past.bytes.is_empty());
    }

    // Two parts of one block asked at the same moment: one request, the other waiting for it.
    #[tokio::test]
    async fn fetches_a_block_once_for_parts_asked_at_once() {
        let api = Api::new(BLOCK);
        let blocks = Blocks::default();
        let (a, b) = tokio::join!(
            blocks.read("v", "bytes=0-7", |r| api.fetch(r)),
            blocks.read("v", "bytes=8-15", |r| api.fetch(r)),
        );
        assert_eq!(a.unwrap().bytes, api.file[0..8]);
        assert_eq!(b.unwrap().bytes, api.file[8..16]);
        assert_eq!(api.requests(), 1);
    }

    // Past 96 blocks, the oldest is forgotten and asked again when wanted.
    #[tokio::test]
    async fn forgets_the_oldest_blocks_past_its_limit() {
        let api = Api::new(BLOCK);
        let blocks = Blocks::default();
        for asset in 0..=KEEP_AT_MOST {
            part(&blocks, &api, &format!("a{asset}"), "bytes=0-7").await;
        }
        assert_eq!(api.requests(), KEEP_AT_MOST + 1);
        part(&blocks, &api, "a96", "bytes=0-7").await;
        assert_eq!(api.requests(), KEEP_AT_MOST + 1, "the newest is kept");
        part(&blocks, &api, "a0", "bytes=0-7").await;
        assert_eq!(api.requests(), KEEP_AT_MOST + 2, "the oldest was forgotten");
    }
}
