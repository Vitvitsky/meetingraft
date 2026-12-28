import SwiftUI

struct CloudApprovalView: View {
    let request: CloudRequest
    let approve: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            Label(request.profileName, systemImage: "cloud")
                .font(Theme.Text.title)
            Text(request.engine.displayName + " · " + request.model).foregroundStyle(Theme.textSecondary)
            Text("This sends the entire latest transcript below, including speaker names, to the selected provider. Audio stays on this Mac. Charges may apply.")
                .fixedSize(horizontal: false, vertical: true)
            ScrollView {
                Text(request.source.bodyMarkdown)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(Theme.Space.md)
            }.outlinedPanel()
            HStack {
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button("Send once") {
                    dismiss()
                    approve()
                }.buttonStyle(.themedPrimary)
            }
        }
        .padding(Theme.Space.lg)
        .frame(width: 540, height: 410)
        .background(Theme.surfaceRoot)
    }
}
