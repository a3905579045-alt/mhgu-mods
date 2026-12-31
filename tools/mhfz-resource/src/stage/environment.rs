use super::{Error, NsoBundle, Result, read_f32, read_u16, read_u32};

#[cfg(test)]
mod tests;

/// A light from the NSO environment, before normalization or shader transforms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageLight {
    pub direction: [f32; 3],
    pub diffuse: [u8; 3],
    pub ambient: [u8; 3],
}

/// Source values selected by a static event in Entry[31].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageEnvironment {
    pub fog_start: f32,
    pub fog_end: f32,
    /// Stored RGBA. Vita's single-key path at 81F77BCE copies blue into alpha too.
    pub fog_rgba: [u8; 4],
    /// Record order (top left, top right, bottom left, bottom right).
    pub gradient_rgba: [[u8; 4]; 4],
    pub lights: [StageLight; 3],
}

impl NsoBundle {
    /// Resolve an environment event by its ID (1–6 in the Ancient Ruins).
    /// Only static, full-weight fog, screen gradient and light tracks are supported.
    /// Error offsets are relative to the start of the environment block.
    pub fn environment_for_slot(&self, slot: u8) -> Result<StageEnvironment> {
        let bytes = &self.environment;
        if bytes.len() < 16 {
            return Err(Error::new(0, "missing or truncated NSO environment header"));
        }
        let version = read_u16(bytes, 0)?;
        if version != 1 {
            return Err(Error::new(
                0,
                format!("unsupported NSO environment version {version}"),
            ));
        }

        // Vita 81F7A202 uses six counts at +2..+14 and keeps +14 separately.
        let mut end = 16;
        let mut table = |count_at, stride| -> Result<_> {
            let start = end;
            end += usize::from(read_u16(bytes, count_at)?) * stride;
            if end > bytes.len() {
                return Err(Error::new(start, "truncated NSO environment table"));
            }
            Ok((start..end).step_by(stride))
        };
        let fogs = table(2, 24)?;
        let gradients = table(4, 32)?;
        let events = table(6, 4)?;
        let _regions = table(8, 32)?;
        let lights = table(10, 68)?;
        let _multipliers = table(12, 16)?;
        if end != bytes.len() {
            return Err(Error::new(end, "unexpected trailing NSO environment data"));
        }

        let [light_id, gradient_id, fog_id] = event_tracks(bytes, events, slot)?;
        // Offsets of track ID, weight, fade duration and loop flags in each key.
        let fog = static_key(bytes, fogs, "fog", fog_id, [22, 12, 20, 23])?;
        let gradient = static_key(bytes, gradients, "gradient", gradient_id, [24, 4, 26, 28])?;
        let light = static_key(bytes, lights, "light", light_id, [44, 4, 64, 66])?;
        // 81F7AB70 only draws mode 0 as a screen gradient.
        if bytes[gradient + 25] != 0 {
            return Err(Error::new(gradient + 25, "unsupported NSO gradient mode"));
        }

        // 81F77BA4: start, end, blend weight, then the four color bytes.
        let fog_start = read_f32(bytes, fog + 4)?;
        let fog_end = read_f32(bytes, fog + 8)?;
        if !fog_start.is_finite() || !fog_end.is_finite() || fog_start >= fog_end {
            return Err(Error::new(fog + 4, "invalid NSO fog distances"));
        }
        // 81F7754A packs the four consecutive RGBA values for 8100CEA0.
        Ok(StageEnvironment {
            fog_start,
            fog_end,
            fog_rgba: bytes[fog + 16..fog + 20].try_into().unwrap(),
            gradient_rgba: bytes[gradient + 8..gradient + 24]
                .as_chunks::<4>()
                .0
                .try_into()
                .unwrap(),
            lights: [
                read_light(bytes, light, 0)?,
                read_light(bytes, light, 1)?,
                read_light(bytes, light, 2)?,
            ],
        })
    }
}

// 81F79DEA finds the first matching event. 81F76DEE scans up to opcode 7
// and compares each little-endian u16 operand against an 8-bit track ID.
fn event_tracks(bytes: &[u8], events: impl Iterator<Item = usize>, slot: u8) -> Result<[u16; 3]> {
    let mut tracks = [None; 3];
    let mut commands = events.skip_while(|&pos| bytes[pos] != slot).peekable();
    if commands.peek().is_none() {
        return Err(Error::new(
            6,
            format!("missing NSO environment event {slot}"),
        ));
    }
    for pos in commands {
        if bytes[pos] != slot {
            break;
        }
        match bytes[pos + 1] {
            op @ 1..=3 => {
                let track = &mut tracks[usize::from(op - 1)];
                if track.replace(read_u16(bytes, pos + 2)?).is_some() {
                    return Err(Error::new(
                        pos,
                        format!("repeated opcode {op} in NSO environment event {slot}"),
                    ));
                }
            }
            7 => {
                return match tracks {
                    [Some(light), Some(gradient), Some(fog)] => Ok([light, gradient, fog]),
                    _ => Err(Error::new(
                        pos,
                        format!("incomplete NSO environment event {slot}"),
                    )),
                };
            }
            op => {
                return Err(Error::new(
                    pos + 1,
                    format!("unsupported opcode {op} in NSO environment event {slot}"),
                ));
            }
        }
    }
    Err(Error::new(
        6,
        format!("unterminated NSO environment event {slot}"),
    ))
}

fn static_key(
    bytes: &[u8],
    rows: impl Iterator<Item = usize>,
    name: &str,
    id: u16,
    [id_at, weight_at, fade_at, loop_at]: [usize; 4],
) -> Result<usize> {
    let mut keys = rows.filter(|&pos| u16::from(bytes[pos + id_at]) == id);
    let pos = keys
        .next()
        .ok_or_else(|| Error::new(0, format!("missing NSO {name} track {id}")))?;
    // 81F77D80, 81F77A40 and 81F786DE advance the fade by two ticks per update.
    // A persistent single key must reach full weight on its first update.
    if keys.next().is_some()
        || read_u32(bytes, pos)? != 0
        || read_f32(bytes, pos + weight_at)? != 1.0
        || read_u16(bytes, pos + fade_at)? > 2
        || bytes[pos + loop_at] & 1 == 0
    {
        return Err(Error::new(
            pos,
            format!("unsupported non-static or blended NSO {name} track {id}"),
        ));
    }
    Ok(pos)
}

// 81F77EF4 reads three vectors followed by separate diffuse and ambient RGB arrays.
fn read_light(bytes: &[u8], base: usize, i: usize) -> Result<StageLight> {
    let pos = base + 8 + 12 * i;
    let direction = [
        read_f32(bytes, pos)?,
        read_f32(bytes, pos + 4)?,
        read_f32(bytes, pos + 8)?,
    ];
    if !direction.into_iter().all(f32::is_finite) {
        return Err(Error::new(pos, "invalid NSO light direction"));
    }
    let diffuse = base + 45 + 3 * i;
    let ambient = base + 54 + 3 * i;
    Ok(StageLight {
        direction,
        diffuse: bytes[diffuse..diffuse + 3].try_into().unwrap(),
        ambient: bytes[ambient..ambient + 3].try_into().unwrap(),
    })
}
