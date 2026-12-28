import SwiftUI

struct SidebarView: View {
    @Binding var selection: AppDestination
    let isRecording: Bool

    var body: some View {
        VStack(spacing: Theme.Space.xxs) {
            ForEach(AppDestination.allCases) { destination in
                NavigationRow(title: destination.title, icon: destination.systemImage,
                              selected: selection == destination,
                              recording: destination == .liveCaptions && isRecording)
                {
                    selection = destination
                }
            }
            Spacer()
            SettingsLink {
                Label("Settings", systemImage: "gearshape")
                    .frame(maxWidth: .infinity, minHeight: Theme.Layout.navigationRow, alignment: .leading)
                    .padding(.horizontal, Theme.Space.sm)
                    .contentShape(Rectangle())
            }
        }
        .buttonStyle(.plain)
        .font(Theme.Text.navigation)
        .foregroundStyle(Theme.textPrimary)
        .padding(.horizontal, Theme.Space.sm)
        .padding(.vertical, Theme.Space.lg)
        .frame(width: Theme.Layout.sidebar)
        .background(Theme.surface)
    }
}
