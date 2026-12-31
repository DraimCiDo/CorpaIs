// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! A large file for a ZIP, squeezed on every processor at once. It is cut into
//! pieces, and each is squeezed by itself, knowing what came right before it.
//! Put together they are one stream like any other: whatever opens a ZIP opens
//! this one. (The idea is pigz'.)

use std::io::{self, Read, Seek, SeekFrom, Write};

use flate2::{Compress, Compression, Crc, FlushCompress, Status};

use super::side_by_side;

const PIECE: usize = 1 << 20;
/// So far back a stream can refer to.
const BEFORE: usize = 32 << 10;

/// What came of it.
#[derive(Debug, PartialEq)]
pub struct Squeezed {
    pub crc: u32,
    pub size: u64,
    pub packed: u64,
}

/// Fills `buf` as far as there is something.
fn fill(from: &mut impl Read, buf: &mut Vec<u8>) -> io::Result<()> {
    buf.clear();
    from.take(PIECE as u64).read_to_end(buf).map(drop)
}

fn piece(data: &[u8], before: &[u8], level: u32, is_last: bool) -> io::Result<(Vec<u8>, Crc)> {
    let mut c = Compress::new(Compression::new(level), false);
    if !before.is_empty() {
        c.set_dictionary(before).map_err(io::Error::other)?;
    }
    let mut out = Vec::with_capacity(data.len() / 2 + 1024);
    // A piece ends at a whole byte, and the last one ends the stream.
    let flush = if is_last { FlushCompress::Finish } else { FlushCompress::Sync };
    loop {
        if out.capacity() - out.len() < 64 {
            out.reserve(data.len() / 4 + 1024);
        }
        let done = c.compress_vec(&data[c.total_in() as usize..], &mut out, flush).map_err(io::Error::other)?;
        let has_room = out.len() < out.capacity();
        if done == Status::StreamEnd || (!is_last && c.total_in() as usize == data.len() && has_room) {
            break;
        }
    }
    let mut crc = Crc::new();
    crc.update(data);
    Ok((out, crc))
}

/// Whether it would get smaller: films, pictures and archives hardly do, and
/// squeezing them takes long for nothing. Looks at some places all over it: a
/// film has a list somewhere that would, but that is little of it.
pub fn is_worth(from: &mut (impl Read + Seek), size: u64) -> io::Result<bool> {
    const LOOKS: u64 = 16;
    const LOOK: u64 = 64 << 10;
    let (mut buf, mut seen, mut packed) = (Vec::new(), 0, 0);
    for i in 0..LOOKS {
        from.seek(SeekFrom::Start(size.saturating_sub(LOOK) / (LOOKS - 1) * i))?;
        buf.clear();
        from.by_ref().take(LOOK).read_to_end(&mut buf)?;
        seen += buf.len();
        packed += piece(&buf, &[], 1, true)?.0.len();
    }
    Ok(packed * 100 < seen * 95)
}

/// Squeezes all of `from` into `to`. `done` hears how much was read, and can stop it.
pub fn squeeze(from: &mut impl Read, to: &mut impl Write, level: u32, done: impl Fn(usize) -> io::Result<()>) -> io::Result<Squeezed> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut pieces: Vec<Vec<u8>> = vec![Vec::with_capacity(PIECE); threads * 2];
    let (mut before, mut crc, mut size, mut packed) = (Vec::new(), Crc::new(), 0, 0);
    loop {
        let mut n = 0;
        // One that isn't full is the last, even if it is empty.
        while n < pieces.len() && (n == 0 || pieces[n - 1].len() == PIECE) {
            fill(from, &mut pieces[n])?;
            n += 1;
        }
        let ends = pieces[n - 1].len() < PIECE;
        let jobs: Vec<usize> = (0..n).collect();
        let squeezed = side_by_side(&jobs, threads, |&i| {
            let before = if i == 0 { &before[..] } else { &pieces[i - 1][PIECE - BEFORE..] };
            piece(&pieces[i], before, level, ends && i == n - 1)
        });
        for (i, s) in squeezed.into_iter().enumerate() {
            let (bytes, sum) = s?;
            to.write_all(&bytes)?;
            packed += bytes.len() as u64;
            size += pieces[i].len() as u64;
            crc.combine(&sum);
            done(pieces[i].len())?;
        }
        if ends {
            return Ok(Squeezed { crc: crc.sum(), size, packed });
        }
        before = pieces[n - 1][PIECE - BEFORE..].to_vec();
    }
}

/// A ZIP with only this one file in it, all of it written by us: from there the
/// entry is taken over into the real one as it is. `body` writes what is in it.
pub fn alone(to: &mut (impl Write + Seek), name: &str, time: (u16, u16), body: impl FnOnce(&mut dyn Write) -> io::Result<Squeezed>) -> io::Result<()> {
    const VERSION: u16 = 45;
    const UTF8: u16 = 0x0800;
    const DEFLATED: u16 = 8;
    const LARGE: u32 = u32::MAX;
    let name = name.as_bytes();
    let len = u16::try_from(name.len()).map_err(|_| io::Error::other("the name is too long"))?;
    let u16s = |all: &[u16]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    let u32s = |all: &[u32]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    let u64s = |all: &[u64]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    // Sizes are always written long: how large it gets isn't known before.
    let head = |s: &Squeezed| [u32s(&[0x0403_4B50]), u16s(&[VERSION, UTF8, DEFLATED, time.1, time.0]), u32s(&[s.crc, LARGE, LARGE]), u16s(&[len, 20]), name.to_vec(), u16s(&[1, 16]), u64s(&[s.size, s.packed])].concat();
    let nothing = head(&Squeezed { crc: 0, size: 0, packed: 0 });
    to.write_all(&nothing)?;
    let done = body(to)?;
    let list_at = to.stream_position()?;
    if list_at != nothing.len() as u64 + done.packed {
        return Err(io::Error::other("not all of it was written"));
    }
    to.seek(SeekFrom::Start(0))?;
    to.write_all(&head(&done))?;
    to.seek(SeekFrom::Start(list_at))?;
    let list = [u32s(&[0x0201_4B50]), u16s(&[3 << 8 | VERSION, VERSION, UTF8, DEFLATED, time.1, time.0]), u32s(&[done.crc, LARGE, LARGE]), u16s(&[len, 20, 0, 0, 0]), u32s(&[0o100_644 << 16, 0]), name.to_vec(), u16s(&[1, 16]), u64s(&[done.size, done.packed])].concat();
    to.write_all(&list)?;
    let end_at = list_at + list.len() as u64;
    to.write_all(&[u32s(&[0x0606_4B50]), u64s(&[44]), u16s(&[VERSION, VERSION]), u32s(&[0, 0]), u64s(&[1, 1, list.len() as u64, list_at])].concat())?;
    to.write_all(&[u32s(&[0x0706_4B50, 0]), u64s(&[end_at]), u32s(&[1])].concat())?;
    to.write_all(&[u32s(&[0x0605_4B50]), u16s(&[0, 0, 1, 1]), u32s(&[list.len() as u32, LARGE]), u16s(&[0])].concat())?;
    to.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something that can be squeezed, and refers back over a piece's end.
    fn text(len: usize) -> Vec<u8> {
        let mut n = 12_345u32;
        let mut out = Vec::with_capacity(len + 40);
        while out.len() < len {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            out.extend_from_slice(format!("line {} of ছবি, ", n >> 20).as_bytes());
        }
        out.truncate(len);
        out
    }

    fn there_and_back(data: &[u8], level: u32) -> usize {
        let mut packed = Vec::new();
        let read = std::cell::Cell::new(0);
        let s = squeeze(&mut &data[..], &mut packed, level, |n| { read.set(read.get() + n); Ok(()) }).unwrap();
        let mut back = Vec::new();
        flate2::read::DeflateDecoder::new(&packed[..]).read_to_end(&mut back).unwrap();
        assert!(back == data, "{} bytes", data.len());
        let mut crc = Crc::new();
        crc.update(data);
        assert_eq!((s, read.get()), (Squeezed { crc: crc.sum(), size: data.len() as u64, packed: packed.len() as u64 }, data.len()));
        packed.len()
    }

    #[test]
    fn pieces_put_together_are_one_stream() {
        let threads = std::thread::available_parallelism().unwrap().get();
        // Also when it ends right where a piece, or a round of them, does.
        for len in [0, 1, PIECE - 1, PIECE, PIECE + 1, 2 * PIECE, threads * 2 * PIECE, threads * 2 * PIECE + 7] {
            there_and_back(&text(len), 1);
        }
        let data = text(5 * PIECE + 77);
        let mut one = flate2::write::DeflateEncoder::new(Vec::new(), Compression::new(6));
        one.write_all(&data).unwrap();
        let (ours, theirs) = (there_and_back(&data, 6), one.finish().unwrap().len());
        assert!(ours < theirs + theirs / 50, "hardly larger than in one go: {ours} and {theirs}");
        // What can't be squeezed comes out right too.
        let mut n = 1u64;
        let noise: Vec<u8> = (0..3 * PIECE).map(|_| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; n as u8 }).collect();
        assert!(there_and_back(&noise, 6) < noise.len() + noise.len() / 500);
    }

    #[test]
    fn what_cannot_get_smaller_is_left_alone() {
        let mut n = 1u64;
        let noise: Vec<u8> = (0..20 * PIECE).map(|_| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; n as u8 }).collect();
        let worth = |data: &[u8]| is_worth(&mut io::Cursor::new(data), data.len() as u64).unwrap();
        assert!(!worth(&noise));
        assert!(!worth(&[]));
        assert!(!worth(&[&noise[..], &text(PIECE / 4)].concat()), "a film with its list");
        assert!(worth(&text(20 * PIECE)));
        // A film with a lot of text behind it is worth it.
        assert!(worth(&[&noise[..], &text(5 * PIECE)].concat()));
    }

    #[test]
    fn it_can_be_stopped() {
        let data = text(3 * PIECE);
        assert!(squeeze(&mut &data[..], &mut Vec::new(), 1, |_| Err(io::ErrorKind::Interrupted.into())).is_err());
    }
}
