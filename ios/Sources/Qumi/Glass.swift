import SwiftUI

/// Liquid Glass, Apple-only and version-gated, per the PDF plan:
/// "Apple devices that support Liquid Glass must use Liquid Glass UI."
/// Older Apple OS versions get a material fallback with the same layout,
/// so the modern look degrades gracefully instead of breaking.
///
/// The `compiler(>=6.2)` guard matters: `glassEffect` only exists in the
/// Xcode 26 / Swift 6.2 SDK. Without the guard, building with an older
/// Xcode (e.g. an older CI runner image) fails to compile at all, even
/// though the runtime availability check would never reach the call.
/// This has NOT been compiled on macOS yet (no Mac in the build
/// environment where this scaffold was written) — CI is the first check.
struct QumiGlass: ViewModifier {
    var cornerRadius: CGFloat = 16

    func body(content: Content) -> some View {
        #if compiler(>=6.2)
        if #available(iOS 26, macOS 26, tvOS 26, watchOS 26, visionOS 26, *) {
            content.glassEffect(.regular, in: RoundedRectangle(cornerRadius: cornerRadius))
        } else {
            fallback(content)
        }
        #else
        fallback(content)
        #endif
    }

    private func fallback(_ content: Content) -> some View {
        content
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: cornerRadius))
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius)
                    .strokeBorder(Color.primary.opacity(0.08))
            )
    }
}

extension View {
    func qumiGlass(cornerRadius: CGFloat = 16) -> some View {
        modifier(QumiGlass(cornerRadius: cornerRadius))
    }
}
