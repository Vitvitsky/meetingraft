import SwiftUI

struct SummaryBlocks: View {
    let markdown: String

    var body: some View {
        LazyVStack(alignment: .leading, spacing: Theme.Space.sm) {
            ForEach(Array(markdown.components(separatedBy: .newlines).enumerated()), id: \.offset) { _, raw in
                let line = raw.trimmingCharacters(in: .whitespaces)
                if line.hasPrefix("#") {
                    let title = line.drop(while: { $0 == "#" || $0 == " " })
                    Text(heading(String(title)))
                        .font(Theme.Text.title)
                        .padding(.top, Theme.Space.xs)
                } else if !line.isEmpty {
                    let text = line.hasPrefix("- ") ? String(line.dropFirst(2)) : line
                    Text((try? AttributedString(markdown: text)) ?? AttributedString(text))
                        .font(Theme.Text.bodyLarge)
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(Theme.Space.sm)
                        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.Radius.md))
                }
            }
        }.padding(Theme.Space.md)
    }

    private func heading(_ title: String) -> String {
        switch title {
        case "Brief": String(localized: "Meeting summary")
        case "Summary": String(localized: "Summary")
        case "Key points": String(localized: "Key points")
        case "Next steps": String(localized: "Next steps")
        default: title
        }
    }
}
