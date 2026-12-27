//! Ảnh thu nhỏ của các tệp gửi kèm, giữ lại để khỏi đọc nhiều lần.
use crate::{engine::photo::Pic, os::{picture, wake}};
use std::{collections::HashMap, sync::mpsc::{channel, Receiver, Sender}};

type Key = (String, u32);
/// Các ảnh đã thu nhỏ; ảnh mới được đọc ở luồng riêng nên khung không khựng.
pub struct Thumbs { got: HashMap<Key, Option<Pic>>, tx: Sender<(Key, Option<Pic>)>, rx: Receiver<(Key, Option<Pic>)> }
impl Thumbs {
    pub fn new() -> Thumbs { let (tx, rx) = channel(); Thumbs { got: HashMap::new(), tx, rx } }
    pub fn clear(&mut self) { self.got.clear() }
    pub fn get(&mut self, f: &str, n: u32, rad: f32) -> Option<&Pic> {
        while let Ok((k, p)) = self.rx.try_recv() { self.got.insert(k, p); }
        let k = (f.to_string(), n);
        if !self.got.contains_key(&k) {
            self.got.insert(k.clone(), None);
            let (tx, k) = (self.tx.clone(), k.clone());
            std::thread::spawn(move || { let p = picture(&k.0, k.1, rad); let _ = tx.send((k, p)); wake() });
        }
        self.got.get(&k)?.as_ref()
    }
}

