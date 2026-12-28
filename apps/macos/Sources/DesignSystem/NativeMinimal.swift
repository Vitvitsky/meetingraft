import SwiftUI

struct PageTitle<Actions: View>: View {
    let title: LocalizedStringKey
    @ViewBuilder let actions: () -> Actions

    init(_ title: LocalizedStringKey, @ViewBuilder actions: @escaping () -> Actions) {
        self.title = title
        self.actions = actions
    }

    var body: some View {
        HStack(spacing: Theme.Space.sm) {
            Text(title)
                .font(Theme.Text.page)
                .foregroundStyle(Theme.textPrimary)
            Spacer()
            actions()
        }
    }
}

struct SearchBox: View {
    let prompt: String
    @Binding var query: String
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: Theme.Space.xs) {
            Button { focused = true } label: {
                Image(systemName: "magnifyingglass")
            }
            .accessibilityLabel(Text(prompt))
            .buttonStyle(.plain)
            .foregroundStyle(Theme.textSecondary)
            .keyboardShortcut("f")
            TextField(prompt, text: $query)
                .textFieldStyle(.plain)
                .focused($focused)
                .onExitCommand { query = "" }
            if !query.isEmpty {
                Button("Clear search", systemImage: "xmark.circle.fill") {
                    query = ""
                    focused = true
                }
                .labelStyle(.iconOnly)
                .buttonStyle(.plain)
                .foregroundStyle(Theme.textSecondary)
            }
        }
        .font(Theme.Text.bodyLarge)
        .padding(.horizontal, Theme.Space.sm)
        .frame(height: Theme.Layout.field)
        .background(Theme.surfaceRoot)
        .overlay {
            RoundedRectangle(cornerRadius: Theme.Radius.md)
                .strokeBorder(focused ? Theme.accent : Theme.outline, lineWidth: focused ? 2 : 1)
        }
    }
}

struct LibraryRowStyle: ButtonStyle {
    @State private var hovered = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .frame(maxWidth: .infinity, minHeight: Theme.Layout.row, alignment: .leading)
            .padding(.horizontal, Theme.Space.md)
            .background(hovered || configuration.isPressed ? Theme.rowHighlight : Theme.surfaceRoot)
            .contentShape(Rectangle())
            .onHover { hovered = $0 }
    }
}

extension View {
    func outlinedPanel() -> some View {
        let shape = RoundedRectangle(cornerRadius: Theme.Radius.lg)
        return clipShape(shape)
            .overlay { shape.strokeBorder(Theme.outline).allowsHitTesting(false) }
    }
}

struct NavigationRow: View {
    let title: String
    let icon: String
    let selected: Bool
    var recording = false
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.sm) {
                Image(systemName: icon)
                    .font(Theme.Text.title)
                    .frame(width: Theme.Space.lg)
                Text(title)
                    .font(Theme.Text.navigation)
                    .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                if recording {
                    Image(systemName: "record.circle.fill")
                        .foregroundStyle(Theme.error)
                        .accessibilityLabel(Text("Recording"))
                }
            }
            .padding(.horizontal, Theme.Space.xs)
            .frame(minHeight: Theme.Layout.navigationRow)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(selected ? Theme.selectedInk : Theme.textPrimary)
        .background(selected ? Theme.selected : hovered ? Theme.rowHighlight : .clear,
                    in: RoundedRectangle(cornerRadius: Theme.Radius.md))
        .onHover { hovered = $0 }
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
