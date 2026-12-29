// Cuts every app icon of zone from one picture, the iPhone app's own icon
// (assets/brand/icon-1024.png), so that the computer shows the same mark as the phone:
//
//   swift scripts/make-icons.swift              run from the top of the repository, on a Mac
//   swift scripts/make-icons.swift --check      only say whether they match that picture
//
// It writes the Mac app icon, the Windows program icon (zone.ico), the Raycast icon and the
// picture at the top of the README. When the iPhone icon changes its dot, copy the new file
// over icon-1024.png and run this again.
//
// The tray icons are another drawing: scripts/make-tray-icons.swift.
import AppKit

let checking = CommandLine.arguments.contains("--check")
let source = NSBitmapImageRep(data: try Data(contentsOf: URL(fileURLWithPath: "assets/brand/icon-1024.png")))!
precondition(source.pixelsWide == 1024 && source.pixelsHigh == 1024)
let picture = source.cgImage!
let paper = source.colorAt(x: 4, y: 4)!.cgColor
/// The middle of the Z and its dot in the picture.
let mark = CGPoint(x: 551.5, y: 512)

/// How much closer to come: not at all where there is room, and enough at the smallest sizes
/// for the mark to fill three quarters of the plate.
func zoom(_ side: Int) -> CGFloat {
    switch side { case ...32: 1.7; case ...64: 1.4; case ...128: 1.15; default: 1 }
}

func bitmap(_ side: Int, _ draw: (CGContext, CGFloat) -> Void) -> NSBitmapImageRep {
    let context = CGContext(data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: 0,
                            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.interpolationQuality = .high
    draw(context, CGFloat(side))
    let rep = NSBitmapImageRep(cgImage: context.makeImage()!)
    rep.size = NSSize(width: side, height: side)
    return rep
}

/// The picture on a rounded plate, `corner` being a share of the plate's side.
func plate(_ context: CGContext, _ rect: CGRect, corner: CGFloat, zoom: CGFloat) {
    context.saveGState()
    context.addPath(CGPath(roundedRect: rect, cornerWidth: rect.width * corner, cornerHeight: rect.width * corner, transform: nil))
    context.clip()
    context.setFillColor(paper)
    context.fill(rect)
    // Closer in, the mark itself is centered; at full size it sits where the iPhone has it.
    let unit = rect.width * zoom / 1024
    let center = zoom > 1 ? mark : CGPoint(x: 512, y: 512)
    context.draw(picture, in: CGRect(x: rect.midX - center.x * unit, y: rect.midY - (1024 - center.y) * unit, width: 1024 * unit, height: 1024 * unit))
    context.restoreGState()
}

/// Apple's grid for a Mac icon: an 824 pt rounded square in a 1024 pt canvas, with its shadow
/// and a hairline of light, so the plate reads on a dark Dock.
func mac(_ side: Int) -> NSBitmapImageRep {
    bitmap(side) { context, s in
        let unit = s / 1024
        let rect = CGRect(x: 100 * unit, y: 100 * unit, width: 824 * unit, height: 824 * unit)
        let shape = CGPath(roundedRect: rect, cornerWidth: 185.4 * unit, cornerHeight: 185.4 * unit, transform: nil)
        context.saveGState()
        context.setShadow(offset: CGSize(width: 0, height: -10 * unit), blur: 22 * unit, color: CGColor(gray: 0, alpha: 0.32))
        context.addPath(shape)
        context.setFillColor(paper)
        context.fillPath()
        context.restoreGState()
        plate(context, rect, corner: 0.225, zoom: zoom(side))
        context.addPath(CGPath(roundedRect: rect.insetBy(dx: 1.5 * unit, dy: 1.5 * unit), cornerWidth: 184 * unit, cornerHeight: 184 * unit, transform: nil))
        context.setStrokeColor(CGColor(gray: 1, alpha: 0.07))
        context.setLineWidth(3 * unit)
        context.strokePath()
    }
}

/// Windows and Raycast icons fill their square.
func square(_ side: Int) -> NSBitmapImageRep {
    bitmap(side) { context, s in
        let inset = side >= 32 ? s * 0.03 : 0
        plate(context, CGRect(x: inset, y: inset, width: s - inset * 2, height: s - inset * 2), corner: 0.21, zoom: zoom(side))
    }
}

func png(_ rep: NSBitmapImageRep) -> Data { rep.representation(using: .png, properties: [:])! }

/// An .ico file: a list of pictures, each stored as a PNG.
func ico(_ sides: [Int]) -> Data {
    let images = sides.map { png(square($0)) }
    var data = Data()
    func put16(_ value: Int) { data.append(contentsOf: [UInt8(value & 0xFF), UInt8((value >> 8) & 0xFF)]) }
    func put32(_ value: Int) { put16(value & 0xFFFF); put16((value >> 16) & 0xFFFF) }
    put16(0); put16(1); put16(sides.count)
    var offset = 6 + 16 * sides.count
    for (side, image) in zip(sides, images) {
        data.append(contentsOf: [UInt8(side >= 256 ? 0 : side), UInt8(side >= 256 ? 0 : side), 0, 0])
        put16(1); put16(32); put32(image.count); put32(offset)
        offset += image.count
    }
    return images.reduce(into: data) { $0.append($1) }
}

var files: [(path: String, data: Data)] = [
    ("assets/windows/zone.ico", ico([16, 20, 24, 32, 40, 48, 64, 128, 256])),
    ("raycast-extension/assets/icon.png", png(square(512))),
    ("docs/media/icon.png", png(square(256))),
]
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] { files.append(("mac/Zone/Assets.xcassets/AppIcon.appiconset/icon-\(points)@\(scale)x.png", png(mac(points * scale)))) }
}
var stale: [String] = []
for file in files {
    let url = URL(fileURLWithPath: file.path)
    if checking { if (try? Data(contentsOf: url)) != file.data { stale.append(file.path) } } else { try file.data.write(to: url) }
}
if !stale.isEmpty {
    print("Not cut from assets/brand/icon-1024.png: \(stale.joined(separator: ", ")). Run swift scripts/make-icons.swift")
    exit(1)
}
print(checking ? "All \(files.count) icon files match the iPhone's icon." : "Wrote \(files.count) icon files.")
