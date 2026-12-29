import AppKit
import CoreText
// From the project root, after verify_newtype.py --case showcase:
// swift plugins/equipment-newtype/tests/render_panels.swift
import Foundation

// Draw captured logical GU menu commands off screen. The illustration is
// the design backdrop for layout review. The live game uses the GU mannequin.
let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
let fontURL = root.appendingPathComponent(
  "plugins/equipment-newtype/fonts/NewtypeSansSC-Medium.otf")
CTFontManagerRegisterFontsForURL(fontURL as CFURL, .process, nil)
let dir = root.appendingPathComponent("dist/newtype-replay", isDirectory: true)
let bg = root.appendingPathComponent("docs/design/newtype-ui/images/camp.png")
guard let back = NSImage(contentsOf: bg) else {
  fatalError("Missing design backdrop at \(bg.path)")
}
func col(_ a: Any) -> NSColor {
  let v = (a as! NSNumber).intValue
  return NSColor(
    srgbRed: CGFloat(v & 255) / 255, green: CGFloat((v >> 8) & 255) / 255,
    blue: CGFloat((v >> 16) & 255) / 255, alpha: CGFloat(v >> 24) / 255)
}
func n(_ v: Any) -> CGFloat { CGFloat((v as! NSNumber).doubleValue) }
let frames = try FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)
  .filter { $0.pathExtension == "json" }
guard !frames.isEmpty else { fatalError("Run verify_newtype.py --case showcase first.") }
for f in frames {
  let list = try JSONSerialization.jsonObject(with: Data(contentsOf: f)) as! [[Any]]
  let image = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: 1280, pixelsHigh: 720, bitsPerSample: 8, samplesPerPixel: 4,
    hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
  NSGraphicsContext.saveGraphicsState()
  let cg = NSGraphicsContext(bitmapImageRep: image)!.cgContext
  cg.translateBy(x: 0, y: 720)
  cg.scaleBy(x: 1, y: -1)
  NSGraphicsContext.current = NSGraphicsContext(cgContext: cg, flipped: true)
  back.draw(
    in: NSRect(x: 0, y: 0, width: 1280, height: 720), from: .zero, operation: .copy, fraction: 1,
    respectFlipped: true, hints: nil)
  for cmd in list {
    let c = col(cmd[1])
    c.set()
    switch cmd[0] as! String {
    case "rect":
      let r = NSRect(x: n(cmd[2]), y: n(cmd[3]), width: n(cmd[4]), height: n(cmd[5]))
      if col(cmd[6]) == c {
        r.fill()
      } else {
        NSGradient(starting: c, ending: col(cmd[6]))!.draw(in: r, angle: 0)
      }
    case "path":
      let p = NSBezierPath()
      let points = cmd[2] as! [[NSNumber]]
      for (i, k) in points.enumerated() {
        let v = NSPoint(x: n(k[0]), y: n(k[1]))
        if i == 0 { p.move(to: v) } else { p.line(to: v) }
      }
      if n(cmd[4]) > 0 { p.close() }
      if n(cmd[3]) > 0 {
        p.lineWidth = n(cmd[3])
        p.lineJoinStyle = .round
        p.stroke()
      } else {
        p.fill()
      }
    case "text":
      let size = n(cmd[4])
      let font = NSFont(name: "NewtypeSansSC-Medium", size: size)!
      let text = cmd[5] as! NSString
      text.draw(
        at: NSPoint(x: n(cmd[2]), y: n(cmd[3]) - size * 0.19),
        withAttributes: [.font: font, .foregroundColor: c])
    default: fatalError("Unrecognized draw call in \(f.lastPathComponent)")
    }
  }
  NSGraphicsContext.restoreGraphicsState()
  try image.representation(using: .png, properties: [:])!.write(
    to: f.deletingPathExtension().appendingPathExtension("png"))
}
print("Rendered \(frames.count) offline frames in \(dir.path)")
