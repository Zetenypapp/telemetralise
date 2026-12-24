//! Reads a recording made by Spotter: each packet with the milliseconds since the start.

use std::io::{BufReader, Read};
use std::path::Path;

const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];

pub struct Capture(Box<dyn Read + Send>);

impl Capture {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let mut head = [0u8; 4];
        let packed = std::fs::File::open(path)?.read(&mut head)? == 4 && head == ZSTD_MAGIC;
        let file = BufReader::with_capacity(1 << 20, std::fs::File::open(path)?);
        Ok(Self(if packed { Box::new(BufReader::new(zstd::stream::read::Decoder::with_buffer(file)?)) } else { Box::new(file) }))
    }
}

/// A recording that was cut off simply ends there.
impl Iterator for Capture {
    type Item = (u32, Vec<u8>);
    fn next(&mut self) -> Option<Self::Item> {
        let mut head = [0u8; 6];
        self.0.read_exact(&mut head).ok()?;
        let mut packet = vec![0; u16::from_le_bytes([head[4], head[5]]) as usize];
        self.0.read_exact(&mut packet).ok()?;
        Some((u32::from_le_bytes(head[..4].try_into().unwrap()), packet))
    }
}
