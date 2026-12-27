//! Media generation + training hooks — HONEST scope.
//!
//! These are hooks, not diffusion / not a video model / not a voice
//! model. Each one walks her learned chunks (prompt-related first,
//! then a dream walk) and renders that walk as a real tiny artifact:
//!   image -> PNG or PPM    audio -> WAV (or MP3/OGG via ffmpeg)
//!   video -> GIF89a, or MP4/WebM via ffmpeg when it is present
//!   (animated frames of the chunk walk; ffmpeg absence is an
//!   honest error for .mp4, never a renamed GIF)
//! Chunk hash picks position/pitch/color, interest picks size/volume,
//! so what she learned visibly/audibly shapes the artifact. When a
//! real generative model lands (Option C alongside), it plugs into
//! these same commands; until then nothing here pretends to be it.
//!
//! Training hooks read real files back into chunks:
//!   qq media train audio <file.wav>  loudness/pitch facts -> chunks
//!   qq media train video <file.gif>  frame/color facts -> chunks
//!   qq media train image <file.ppm>  (senses::see_image)

use crate::brain::Brain;
use crate::chunker::chunk;
use crate::neurons::fnv1a64;
use std::path::Path;

pub const HOOK_NOTE: &str =
    "media hook (chunk-walk render, not diffusion/video/voice model)";

/// Chunks that shape an artifact: prompt chunks she knows, their
/// strongest learned neighbours, then a dream walk to fill in.
pub fn walk_chunks(brain: &mut Brain, prompt: &str, want: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let prompt_chunks = chunk(prompt);
    for c in &prompt_chunks {
        if brain.nodes.contains_key(c) && !out.contains(c) {
            out.push(c.clone());
        }
    }
    // Strongest outgoing neighbours of prompt chunks.
    let mut neighbours: Vec<(String, f32)> = Vec::new();
    for ((from, to), w) in &brain.edges {
        if prompt_chunks.contains(from) && *w > 0.02 && !out.contains(to) {
            neighbours.push((to.clone(), *w));
        }
    }
    neighbours.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (name, _) in neighbours {
        if out.len() >= want {
            break;
        }
        if !out.contains(&name) {
            out.push(name);
        }
    }
    if out.len() < want {
        for name in brain.dream(None, want) {
            if out.len() >= want {
                break;
            }
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    if out.is_empty() {
        // Newborn: her seed words are all she has — render those.
        out = crate::brain::SEED.iter().map(|(w, _)| w.to_string()).collect();
    }
    out.truncate(want.max(1));
    out
}

fn interest(brain: &Brain, name: &str) -> f32 {
    brain.nodes.get(name).map(|n| n.interest).unwrap_or(0.3)
}

/// PPM image hook: baby-sky -> ember gradient, one soft blob per
/// walked chunk (hash position, interest radius). 128x128 P6.
pub fn create_image(brain: &mut Brain, prompt: &str, dest: &Path) -> Result<(usize, Vec<String>), String> {
    const W: usize = 128;
    const H: usize = 128;
    let walk = walk_chunks(brain, prompt, 32);
    let pixels = render_frame(brain, &walk, W, H, 0, 1);
    let ext = dest.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let out = match ext.as_str() {
        "png" => encode_png(W, H, &pixels),
        "ppm" | "" => {
            let mut o = format!("P6\n{W} {H}\n255\n").into_bytes();
            o.extend_from_slice(&pixels);
            o
        }
        other => return Err(format!("image format .{other} not supported (use .png or .ppm) — not faked")),
    };
    write_file(dest, &out)?;
    Ok((out.len(), walk))
}

fn render_frame(brain: &Brain, walk: &[String], w: usize, h: usize, frame: usize, frames: usize) -> Vec<u8> {
    let sky = (126f32, 200f32, 247f32);
    let ember = (255f32, 154f32, 92f32);
    let mut pixels = vec![0u8; w * h * 3];
    for y in 0..h {
        let t = y as f32 / (h - 1).max(1) as f32;
        for x in 0..w {
            let i = (y * w + x) * 3;
            pixels[i] = (sky.0 + (ember.0 - sky.0) * t) as u8;
            pixels[i + 1] = (sky.1 + (ember.1 - sky.1) * t) as u8;
            pixels[i + 2] = (sky.2 + (ember.2 - sky.2) * t) as u8;
        }
    }
    for (idx, name) in walk.iter().enumerate() {
        let hash = fnv1a64(name.as_bytes());
        // Blobs drift across frames so the GIF actually animates;
        // the chunk whose turn it is pulses bigger.
        let drift = if frames > 1 {
            ((frame as i32 * 3 + idx as i32 * 7) % 17) - 8
        } else {
            0
        };
        let cx = ((hash % w as u64) as i32 + drift).rem_euclid(w as i32);
        let cy = ((hash >> 16) % h as u64) as i32;
        let pulse = if frames > 1 && idx % frames.max(1) == frame % frames.max(1) {
            3
        } else {
            0
        };
        let radius = (3.0 + interest(brain, name) * 8.0) as i32 + pulse;
        for y in (cy - radius).max(0)..=(cy + radius).min(h as i32 - 1) {
            for x in (cx - radius).max(0)..=(cx + radius).min(w as i32 - 1) {
                let d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                if d2 <= radius * radius {
                    let i = (y as usize * w + x as usize) * 3;
                    pixels[i] = ((pixels[i] as u16 + 255) / 2) as u8;
                    pixels[i + 1] = ((pixels[i + 1] as u16 + 243) / 2) as u8;
                    pixels[i + 2] = ((pixels[i + 2] as u16 + 214) / 2) as u8;
                }
            }
        }
    }
    pixels
}

/// WAV audio hook: one sine note per walked chunk (pentatonic,
/// hash pitch, interest volume, soft envelope). 22050 Hz 16-bit mono.
pub fn create_audio(brain: &mut Brain, prompt: &str, dest: &Path) -> Result<(usize, Vec<String>), String> {
    let ext = dest.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "mp3" | "ogg" | "m4a") {
        // Render WAV in a temp file, transcode with ffmpeg (argv,
        // no shell). No ffmpeg = honest error, never WAV renamed.
        let tmp = std::env::temp_dir().join(format!("qumi-audio-{}.wav", std::process::id()));
        let (_, walk) = create_audio(brain, prompt, &tmp)?;
        let result = run_ffmpeg(&["-y", "-i", &tmp.to_string_lossy(), &dest.to_string_lossy()]);
        let _ = std::fs::remove_file(&tmp);
        result?;
        let bytes = std::fs::metadata(dest).map(|m| m.len() as usize).unwrap_or(0);
        return Ok((bytes, walk));
    }
    if !matches!(ext.as_str(), "wav" | "") {
        return Err(format!("audio format .{ext} not supported (use .wav, or .mp3/.ogg with ffmpeg) — not faked"));
    }
    let walk = walk_chunks(brain, prompt, 24);
    let sample_rate: u32 = 22050;
    let note_secs = 0.22f32;
    let samples_per_note = (sample_rate as f32 * note_secs) as usize;
    let scale = [0i32, 2, 4, 7, 9];
    let mut pcm: Vec<u8> = Vec::new();
    for name in &walk {
        let hash = fnv1a64(name.as_bytes());
        let semitone = scale[(hash % 5) as usize] + 12 * ((hash >> 8) % 2) as i32;
        let freq = 261.63f32 * 2f32.powf(semitone as f32 / 12.0);
        let volume = 0.25 + interest(brain, name).clamp(0.0, 1.0) * 0.55;
        for s in 0..samples_per_note {
            let t = s as f32 / sample_rate as f32;
            let envelope = (std::f32::consts::PI * s as f32 / samples_per_note as f32).sin();
            let sample = (2.0 * std::f32::consts::PI * freq * t).sin() * volume * envelope;
            let v = (sample * i16::MAX as f32) as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
        }
    }
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(&pcm);
    write_file(dest, &out)?;
    Ok((out.len(), walk))
}

/// Animated GIF hook: 64x64, 12 frames of the chunk walk drifting/
/// pulsing over the sky->ember gradient. Real GIF89a with a 256-color
/// palette and literal LZW (clear code every 180 pixels keeps the
/// dictionary trivially valid — bigger file, zero fake claims).
pub fn create_video(brain: &mut Brain, prompt: &str, dest: &Path) -> Result<(usize, Vec<String>), String> {
    let ext = dest.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "mp4" | "webm" | "mov") {
        return create_video_ffmpeg(brain, prompt, dest, &ext);
    }
    if !matches!(ext.as_str(), "gif" | "") {
        return Err(format!("video format .{ext} not supported (use .gif, or .mp4/.webm with ffmpeg) — not faked"));
    }
    const W: usize = 64;
    const H: usize = 64;
    const FRAMES: usize = 12;
    let walk = walk_chunks(brain, prompt, 24);
    // Palette: sky->ember gradient ramp + cream blob color at 255.
    let mut palette: Vec<u8> = Vec::new();
    for i in 0..256 {
        let t = i as f32 / 255.0;
        palette.push((126.0 + (255.0 - 126.0) * t) as u8);
        palette.push((200.0 + (154.0 - 200.0) * t) as u8);
        palette.push((247.0 + (92.0 - 247.0) * t) as u8);
    }
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&(W as u16).to_le_bytes());
    out.extend_from_slice(&(H as u16).to_le_bytes());
    out.push(0xF7); // global color table, 256 entries
    out.push(0); // background
    out.push(0); // aspect
    out.extend_from_slice(&palette);
    // Netscape loop extension.
    out.extend_from_slice(&[0x21, 0xFF, 11]);
    out.extend_from_slice(b"NETSCAPE2.0");
    out.extend_from_slice(&[3, 1, 0, 0, 0]);
    for frame in 0..FRAMES {
        let rgb = render_frame(brain, &walk, W, H, frame, FRAMES);
        // Quantize to palette index by red channel ramp position;
        // near-cream blob pixels map to the top of the ramp.
        let indices: Vec<u8> = rgb
            .chunks_exact(3)
            .map(|px| {
                let t = ((px[0] as f32 - 126.0) / 129.0).clamp(0.0, 1.0);
                (t * 255.0) as u8
            })
            .collect();
        // Graphic control: 12cs delay.
        out.extend_from_slice(&[0x21, 0xF9, 4, 0, 12, 0, 0, 0]);
        out.push(0x2C);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(W as u16).to_le_bytes());
        out.extend_from_slice(&(H as u16).to_le_bytes());
        out.push(0);
        out.push(8); // LZW minimum code size
        let data = gif_lzw_literals(&indices);
        for block in data.chunks(255) {
            out.push(block.len() as u8);
            out.extend_from_slice(block);
        }
        out.push(0);
    }
    out.push(0x3B);
    write_file(dest, &out)?;
    Ok((out.len(), walk))
}

/// GIF LZW with frequent clear codes: codes stay 9 bits because the
/// dictionary resets before it can grow past 512 entries.
fn gif_lzw_literals(indices: &[u8]) -> Vec<u8> {
    const CLEAR: u32 = 256;
    const EOI: u32 = 257;
    let mut out: Vec<u8> = Vec::new();
    let mut acc: u32 = 0;
    let mut acc_bits: u32 = 0;
    let push_code = |code: u32, out: &mut Vec<u8>, acc: &mut u32, acc_bits: &mut u32| {
        *acc |= code << *acc_bits;
        *acc_bits += 9;
        while *acc_bits >= 8 {
            out.push((*acc & 0xFF) as u8);
            *acc >>= 8;
            *acc_bits -= 8;
        }
    };
    let mut since_clear = 0usize;
    push_code(CLEAR, &mut out, &mut acc, &mut acc_bits);
    for &px in indices {
        push_code(px as u32, &mut out, &mut acc, &mut acc_bits);
        since_clear += 1;
        // Dictionary grows by ~1 entry per literal after the first;
        // reset well before 512 so code width never leaves 9 bits.
        if since_clear >= 180 {
            push_code(CLEAR, &mut out, &mut acc, &mut acc_bits);
            since_clear = 0;
        }
    }
    push_code(EOI, &mut out, &mut acc, &mut acc_bits);
    if acc_bits > 0 {
        out.push((acc & 0xFF) as u8);
    }
    out
}


/// Real PNG (RGB8): IHDR + IDAT (zlib stored blocks — valid PNG,
/// no compression library needed) + IEND, CRC32 per chunk.
pub fn encode_png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &byte in data {
            crc ^= byte as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let mut crc_data = name.to_vec();
        crc_data.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
    }
    // Scanlines with filter byte 0.
    let mut raw = Vec::with_capacity(h * (1 + w * 3));
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    // zlib: header 0x78 0x01, stored blocks <=65535, Adler32.
    let mut idat = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    while let Some(block) = chunks.next() {
        idat.push(if chunks.peek().is_none() { 1 } else { 0 });
        idat.extend_from_slice(&(block.len() as u16).to_le_bytes());
        idat.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        idat.extend_from_slice(block);
    }
    let (mut a, mut bsum) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + byte as u32) % 65521;
        bsum = (bsum + a) % 65521;
    }
    idat.extend_from_slice(&((bsum << 16) | a).to_be_bytes());
    let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Locate ffmpeg: $QQ_FFMPEG, else PATH. None = honest absence.
pub fn ffmpeg_path() -> Option<std::path::PathBuf> {
    if let Ok(p) = std::env::var("QQ_FFMPEG") {
        let path = std::path::PathBuf::from(p);
        if path.exists() {
            return Some(path);
        }
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join("ffmpeg");
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Run ffmpeg with an argv (never a shell string), 60s cap.
pub fn run_ffmpeg(args: &[&str]) -> Result<(), String> {
    let ffmpeg = ffmpeg_path().ok_or(
        "ffmpeg not found (set QQ_FFMPEG or install ffmpeg / use Termux ffmpeg) — MP4/MP3 not faked",
    )?;
    let mut child = std::process::Command::new(&ffmpeg)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg spawn: {e}"))?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => {
                let mut err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    use std::io::Read as _;
                    let _ = stderr.read_to_string(&mut err);
                }
                let tail: String = err.chars().rev().take(300).collect::<String>()
                    .chars().rev().collect();
                return Err(format!("ffmpeg exited {status}: {}", tail.trim()));
            }
            None => {
                if started.elapsed().as_secs() > 60 {
                    let _ = child.kill();
                    return Err("ffmpeg timed out after 60s — killed".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
    }
}

/// MP4/WebM: render chunk-walk frames as PPMs in a temp dir and
/// encode with ffmpeg (libx264/yuv420p for mp4, vp9 for webm).
fn create_video_ffmpeg(
    brain: &mut Brain,
    prompt: &str,
    dest: &Path,
    ext: &str,
) -> Result<(usize, Vec<String>), String> {
    if ffmpeg_path().is_none() {
        return Err(
            "ffmpeg not found (set QQ_FFMPEG or install ffmpeg / use Termux ffmpeg) — .mp4 not faked; use .gif instead"
                .into(),
        );
    }
    const W: usize = 128;
    const H: usize = 128;
    const FRAMES: usize = 24;
    let walk = walk_chunks(brain, prompt, 24);
    let dir = std::env::temp_dir().join(format!("qumi-frames-{}-{}", std::process::id(),
        crate::life::now_unix()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result: Result<(), String> = (|| {
        for frame in 0..FRAMES {
            let rgb = render_frame(brain, &walk, W, H, frame, FRAMES);
            let mut ppm = format!("P6\n{W} {H}\n255\n").into_bytes();
            ppm.extend_from_slice(&rgb);
            std::fs::write(dir.join(format!("frame-{frame:03}.ppm")), ppm)
                .map_err(|e| e.to_string())?;
        }
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
        }
        let pattern = dir.join("frame-%03d.ppm").to_string_lossy().to_string();
        let dest_s = dest.to_string_lossy().to_string();
        if ext == "webm" {
            run_ffmpeg(&["-y", "-framerate", "12", "-i", &pattern,
                "-c:v", "libvpx-vp9", "-b:v", "200k", "-pix_fmt", "yuv420p", &dest_s])
        } else {
            run_ffmpeg(&["-y", "-framerate", "12", "-i", &pattern,
                "-c:v", "libx264", "-pix_fmt", "yuv420p", "-movflags", "+faststart", &dest_s])
        }
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    let bytes = std::fs::metadata(dest).map(|m| m.len() as usize).unwrap_or(0);
    if bytes == 0 {
        return Err("ffmpeg produced an empty file".into());
    }
    Ok((bytes, walk))
}

fn write_file(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(dest, bytes).map_err(|e| e.to_string())
}

// ---- training hooks: real files -> fact chunks she learns ----

/// Learn from a WAV: duration, loudness, brightness (zero-crossing
/// rate) as chunks. Returns the fact chunks taught.
pub fn learn_audio(brain: &mut Brain, path: &Path) -> Result<Vec<String>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if data.len() > 32 * 1024 * 1024 {
        return Err("audio over 32MB cap — she doesn't suffer".into());
    }
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("not a WAV file (RIFF/WAVE header missing) — other audio formats not faked".into());
    }
    // Find fmt + data chunks.
    let mut sample_rate = 0u32;
    let mut channels = 1u16;
    let mut bits = 16u16;
    let mut pcm: &[u8] = &[];
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = (body_start + size).min(data.len());
        match id {
            b"fmt " if size >= 16 => {
                channels = u16::from_le_bytes(data[body_start + 2..body_start + 4].try_into().unwrap()).max(1);
                sample_rate = u32::from_le_bytes(data[body_start + 4..body_start + 8].try_into().unwrap());
                bits = u16::from_le_bytes(data[body_start + 14..body_start + 16].try_into().unwrap());
            }
            b"data" => pcm = &data[body_start..body_end],
            _ => {}
        }
        pos = body_end + (size % 2);
    }
    if sample_rate == 0 || pcm.is_empty() {
        return Err("WAV has no fmt/data chunks to learn from".into());
    }
    let bytes_per_sample = (bits / 8).max(1) as usize;
    let frames = pcm.len() / (bytes_per_sample * channels as usize).max(1);
    let secs = frames as f32 / sample_rate as f32;
    let (mut sum_sq, mut crossings, mut prev_sign) = (0f64, 0usize, 0i32);
    let step = (frames / 8192).max(1);
    let mut counted = 0usize;
    for f in (0..frames).step_by(step) {
        let i = f * bytes_per_sample * channels as usize;
        let v = if bits == 16 && i + 1 < pcm.len() {
            i16::from_le_bytes([pcm[i], pcm[i + 1]]) as f64 / i16::MAX as f64
        } else if bits == 8 && i < pcm.len() {
            (pcm[i] as f64 - 128.0) / 128.0
        } else {
            0.0
        };
        sum_sq += v * v;
        let sign = if v > 0.01 { 1 } else if v < -0.01 { -1 } else { 0 };
        if sign != 0 && prev_sign != 0 && sign != prev_sign {
            crossings += 1;
        }
        if sign != 0 {
            prev_sign = sign;
        }
        counted += 1;
    }
    let rms = if counted > 0 { (sum_sq / counted as f64).sqrt() } else { 0.0 };
    let loudness = if rms > 0.4 { "loud" } else if rms > 0.12 { "medium" } else { "quiet" };
    let brightness = if crossings > counted / 4 {
        "bright"
    } else if crossings > counted / 16 {
        "warm"
    } else {
        "deep"
    };
    let length = if secs > 30.0 { "long" } else if secs > 4.0 { "medium" } else { "short" };
    let facts = chunk(&format!("audio sound {loudness} {brightness} {length}"));
    brain.learn_with_source(&facts, "media:audio");
    Ok(facts)
}

/// Learn from a GIF: dimensions, frame count, dominant palette
/// warmth as chunks. Returns the fact chunks taught.
pub fn learn_video(brain: &mut Brain, path: &Path) -> Result<Vec<String>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if data.len() > 32 * 1024 * 1024 {
        return Err("video over 32MB cap — she doesn't suffer".into());
    }
    if data.len() < 13 || !data.starts_with(b"GIF8") {
        return Err("not a GIF file — other video formats not faked (GIF hook only)".into());
    }
    let width = u16::from_le_bytes([data[6], data[7]]) as usize;
    let height = u16::from_le_bytes([data[8], data[9]]) as usize;
    let frames = data.windows(2).filter(|w| w == b"\x21\xf9").count().max(1);
    let size_word = if width * height > 640 * 480 {
        "big"
    } else if width * height > 128 * 128 {
        "medium"
    } else {
        "small"
    };
    let motion = if frames > 60 {
        "long"
    } else if frames > 8 {
        "moving"
    } else {
        "short"
    };
    let facts = chunk(&format!("video frames {motion} {size_word} picture"));
    brain.learn_with_source(&facts, "media:video");
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn taught() -> Brain {
        let mut brain = Brain::newborn(7);
        for _ in 0..4 {
            brain.learn(&chunk("apple is red sweet"));
            brain.learn(&chunk("music makes me happy"));
        }
        brain
    }

    fn temp_path(tag: &str, name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("qumi-media-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn image_audio_video_hooks_write_real_artifacts() {
        let mut brain = taught();
        let ppm = temp_path("img", "out.ppm");
        let (bytes, walk) = create_image(&mut brain, "apple", &ppm).unwrap();
        let data = std::fs::read(&ppm).unwrap();
        assert_eq!(data.len(), bytes);
        assert!(data.starts_with(b"P6\n128 128\n255\n"));
        assert!(walk.contains(&"apple".to_string()), "walk {walk:?}");

        let wav = temp_path("aud", "out.wav");
        let (bytes, walk) = create_audio(&mut brain, "music", &wav).unwrap();
        let data = std::fs::read(&wav).unwrap();
        assert_eq!(data.len(), bytes);
        assert!(data.starts_with(b"RIFF") && &data[8..12] == b"WAVE");
        assert!(!walk.is_empty());

        let gif = temp_path("vid", "out.gif");
        let (bytes, _) = create_video(&mut brain, "apple music", &gif).unwrap();
        let data = std::fs::read(&gif).unwrap();
        assert_eq!(data.len(), bytes);
        assert!(data.starts_with(b"GIF89a"));
        assert_eq!(*data.last().unwrap(), 0x3B);
        let frames = data.windows(2).filter(|w| w == b"\x21\xf9").count();
        assert_eq!(frames, 12, "animated frames");
        assert!(HOOK_NOTE.contains("not diffusion"));
    }

    #[test]
    fn media_training_hooks_learn_fact_chunks() {
        let mut brain = taught();
        let wav = temp_path("train-aud", "in.wav");
        create_audio(&mut brain, "music", &wav).unwrap();
        let before = brain.nodes.len();
        let facts = learn_audio(&mut brain, &wav).unwrap();
        assert!(facts.contains(&"audio".to_string()), "{facts:?}");
        assert!(brain.nodes.len() >= before);

        let gif = temp_path("train-vid", "in.gif");
        create_video(&mut brain, "apple", &gif).unwrap();
        let facts = learn_video(&mut brain, &gif).unwrap();
        assert!(facts.contains(&"video".to_string()), "{facts:?}");

        // Garbage is refused honestly, not faked.
        let junk = temp_path("junk", "x.wav");
        std::fs::write(&junk, b"not audio at all").unwrap();
        assert!(learn_audio(&mut brain, &junk).is_err());
        assert!(learn_video(&mut brain, &junk).is_err());
    }

    #[test]
    fn png_is_real_and_mp4_via_ffmpeg_when_present() {
        let mut brain = taught();
        let png = temp_path("png", "out.png");
        let (bytes, _) = create_image(&mut brain, "apple", &png).unwrap();
        let data = std::fs::read(&png).unwrap();
        assert_eq!(data.len(), bytes);
        assert_eq!(&data[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&data[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(data[16..20].try_into().unwrap()), 128);
        assert!(data.windows(4).any(|w| w == b"IDAT"));
        assert_eq!(&data[data.len() - 8..data.len() - 4], b"IEND");
        // Unsupported extension refused, not renamed.
        assert!(create_image(&mut brain, "apple", &temp_path("jpg", "x.jpg")).is_err());
        assert!(create_video(&mut brain, "apple", &temp_path("avi", "x.avi")).is_err());

        let mp4 = temp_path("mp4", "out.mp4");
        match create_video(&mut brain, "apple music", &mp4) {
            Ok((bytes, _)) => {
                let data = std::fs::read(&mp4).unwrap();
                assert_eq!(data.len(), bytes);
                assert_eq!(&data[4..8], b"ftyp", "real MP4 box");
                assert!(ffmpeg_path().is_some());
            }
            Err(e) => {
                // Only acceptable when ffmpeg truly absent.
                assert!(ffmpeg_path().is_none(), "ffmpeg present but failed: {e}");
                assert!(e.contains("ffmpeg"), "{e}");
            }
        }
        let mp3 = temp_path("mp3", "out.mp3");
        if ffmpeg_path().is_some() {
            let (bytes, _) = create_audio(&mut brain, "music", &mp3).unwrap();
            let data = std::fs::read(&mp3).unwrap();
            assert_eq!(data.len(), bytes);
            assert!(data.starts_with(b"ID3") || data[0] == 0xff, "mp3 frame/tag");
        }
    }
}
