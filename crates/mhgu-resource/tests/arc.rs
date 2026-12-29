use mhgu_resource::arc::{Asset, MODEL, TEXTURE, directory, directory_size, encode, entries};

#[test]
fn a_directory_prefix_locates_the_same_members_as_a_full_read() -> anyhow::Result<()> {
    let payload = vec![1, 2, 3, 4, 5];
    let bytes = encode(&[MODEL, TEXTURE].map(|kind| Asset {
        name: r"test\shared".into(),
        kind,
        data: payload.clone(),
    }))?;
    let length = directory_size(&bytes[..8])?;
    assert_eq!(length, 12 + 2 * 80);
    let prefix = &bytes[..length];
    let records = directory(prefix, bytes.len())?.collect::<anyhow::Result<Vec<_>>>()?;
    assert_eq!(records.len(), 2);
    for (record, entry) in records.iter().zip(entries(&bytes)?) {
        assert_eq!(entry.kind, record.kind);
        assert_eq!(entry.name, record.name);
        assert_eq!(entry.size, record.size);
        assert_eq!(entry.compressed, &bytes[record.range.clone()]);
        assert_eq!(entry.unpack()?, payload);
    }
    assert!(directory(&prefix[..length - 1], bytes.len()).is_err());
    assert!(directory(prefix, bytes.len() - 1)?.last().unwrap().is_err());
    Ok(())
}

#[test]
fn bad_range_and_inconsistent_unpacked_size_are_errors() -> anyhow::Result<()> {
    let mut bytes = encode(&[Asset {
        name: "example".into(),
        kind: MODEL,
        data: vec![0; 65536],
    }])?;
    bytes[84..88].copy_from_slice(&2u32.to_le_bytes());
    assert!(entries(&bytes)?[0].unpack().is_err());
    bytes[88..92].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(entries(&bytes).is_err());
    assert!(directory_size(b"ARC\0\x11\0").is_err());
    Ok(())
}
