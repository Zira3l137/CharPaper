use std::fs::File;
use std::io::BufReader;
use std::io::Read;
use std::path::Path;

use gltf::Document;

use crate::files::SuiteFiles;

// Reads only the JSON, never the binary chunk: that is where the megabytes are.
pub(crate) fn read_document(path: &Path) -> Result<Document, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    document_from(BufReader::new(file), is_glb(path))
}

pub(crate) fn read_document_in(files: &SuiteFiles, file: &Path) -> Result<Document, String> {
    document_from(files.reader(file).map_err(|e| e.to_string())?, is_glb(file))
}

fn is_glb(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb"))
}

fn document_from(mut reader: impl Read, glb: bool) -> Result<Document, String> {
    let json = if glb {
        read_glb_json(reader)?
    } else {
        let mut json = Vec::new();
        reader.read_to_end(&mut json).map_err(|e| e.to_string())?;
        json
    };
    let root = gltf::json::Root::from_slice(&json).map_err(|e| {
        // Bevy can't load this extension at all, and the raw parse error wouldn't tell the artist
        // which export setting to change.
        let pointer = b"KHR_animation_pointer";
        match json.windows(pointer.len()).any(|w| w == pointer) {
            true => "animates properties through KHR_animation_pointer (e.g. focal length), \
                     which Bevy cannot load; turn off animation pointer export in Blender's \
                     glTF exporter"
                .to_string(),
            false => format!("invalid glTF JSON: {e}"),
        }
    })?;
    Document::from_json(root).map_err(|e| e.to_string())
}

// A .glb is a 12-byte header, then the JSON chunk, then usually one binary chunk.
fn read_glb_json(mut file: impl Read) -> Result<Vec<u8>, String> {
    const MAGIC: &[u8; 4] = b"glTF";
    const JSON_CHUNK: u32 = 0x4E4F_534A;

    let mut head = [0u8; 20];
    file.read_exact(&mut head).map_err(|_| "file is too short to be a .glb".to_string())?;

    let word = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
    if &head[0..4] != MAGIC {
        return Err("not a .glb file (bad magic)".to_string());
    }
    if word(4) != 2 {
        return Err(format!("glTF container version {} is not supported", word(4)));
    }
    if word(16) != JSON_CHUNK {
        return Err("first .glb chunk is not JSON".to_string());
    }

    let json_len = u64::from(word(12));
    if json_len + head.len() as u64 > u64::from(word(8)) {
        return Err("JSON chunk exceeds the GLB length".to_string());
    }
    let mut json = Vec::new();
    let read = file.take(json_len).read_to_end(&mut json).map_err(|e| e.to_string())?;
    if read as u64 != json_len {
        return Err("JSON chunk is truncated".to_string());
    }
    Ok(json)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::read_glb_json;

    fn header(total: u32, json: u32) -> Vec<u8> {
        [*b"glTF", 2u32.to_le_bytes(), total.to_le_bytes(), json.to_le_bytes(), *b"JSON"].concat()
    }

    #[test]
    fn json_chunk_size_must_fit_the_glb() {
        let mut bytes = header(24, 8);
        bytes.extend_from_slice(b"{}  ");
        assert_eq!(read_glb_json(&bytes[..]).unwrap_err(), "JSON chunk exceeds the GLB length");
    }

    #[test]
    fn truncated_glb_json_fails_without_reserving_the_declared_length() {
        let mut bytes = header(u32::MAX, u32::MAX - 20);
        bytes.extend_from_slice(b"{}  ");
        assert_eq!(read_glb_json(&bytes[..]).unwrap_err(), "JSON chunk is truncated");
    }

    #[test]
    fn json_read_stops_at_the_end_of_its_chunk() {
        let mut bytes = header(32, 4);
        bytes.extend_from_slice(b"{}  ");
        bytes.extend_from_slice(&[0; 8]);
        let mut reader = Cursor::new(bytes);
        assert_eq!(read_glb_json(&mut reader).unwrap(), b"{}  ");
        assert_eq!(reader.position(), 24);
    }
}
