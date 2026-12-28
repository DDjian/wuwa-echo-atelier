use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::Mutex,
};

const LIMIT: u64 = 2 * 1024 * 1024;
static WRITER: Mutex<()> = Mutex::new(());

pub fn log(line: &str) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = append(&exe.with_file_name("preview.log"), line);
    }
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    let _guard = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    let mut end = line.len().min(LIMIT as usize - 1);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    let len = match fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e),
    };
    if len + end as u64 + 1 > LIMIT {
        let archive = path.with_extension("log.1");
        // A pre-rotation installation may have a much larger log.
        if len > LIMIT {
            fs::OpenOptions::new()
                .write(true)
                .open(path)?
                .set_len(LIMIT)?;
        }
        fs::rename(path, archive)?;
    }
    let mut out = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?;
    writeln!(out, "{}", &line[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotates_at_byte_boundary_and_replaces_archive() {
        let dir = std::env::temp_dir().join(format!("echo-rotation-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let p = dir.join("preview.log");
        let old = dir.join("preview.log.1");
        fs::write(&p, vec![b'a'; LIMIT as usize + 100]).unwrap();
        append(&p, "启动").unwrap();
        assert_eq!(fs::metadata(&old).unwrap().len(), LIMIT);
        append(&p, &"x".repeat(LIMIT as usize - 8)).unwrap();
        assert_eq!(fs::metadata(&p).unwrap().len(), LIMIT);
        append(&p, &"声".repeat(LIMIT as usize / 3 + 1)).unwrap();
        assert!(fs::read_to_string(&old).unwrap().starts_with("启动\n"));
        assert!(fs::read_to_string(&p).unwrap().ends_with('\n'));
        assert!(fs::metadata(&p).unwrap().len() + fs::metadata(&old).unwrap().len() <= 2 * LIMIT);
        fs::remove_dir_all(dir).unwrap();
    }
}
