import ExactAppModules
import ExactModules
import HealthKit

final class SleepModule: ExactModule {
  private static let health = HKHealthStore()
  private static let sleep = HKCategoryType(.sleepAnalysis)
  private static var observer: (query: HKObserverQuery, context: ExactModuleContext)?

  /// Runs in every launch, also when HealthKit starts the app without a window.
  func launch() { Self.observe(context) }

  func allow(context: CallContext, args: LocalSleep_AllowArgs) async throws -> Bool {
    try await Self.health.requestAuthorization(toShare: [], read: [Self.sleep])
    guard let observer = Self.observer else { return false }
    Self.observe(observer.context)
    return true
  }

  func samples(context: CallContext, args: LocalSleep_SamplesArgs) async throws -> String {
    UserDefaults.standard.string(forKey: "samples") ?? "[]"
  }

  func show(context: CallContext, args: LocalSleep_ShowArgs) async throws -> Bool {
    UserDefaults.standard.set(args.text, forKey: "shown")
    return true
  }

  func shown(context: CallContext, args: LocalSleep_ShownArgs) async throws -> String {
    UserDefaults.standard.string(forKey: "shown") ?? "No samples yet"
  }

  private static func observe(_ context: ExactModuleContext) {
    if let observer { health.stop(observer.query) }
    let query = HKObserverQuery(sampleType: sleep, predicate: nil) { _, answer, error in
      // HealthKit takes the answer on any thread.
      nonisolated(unsafe) let answer = answer
      Task { @MainActor in
        // HealthKit stops waking an app that leaves its deliveries unanswered.
        defer { answer() }
        guard error == nil, let kept = try? await read(Self.sleep, from: Self.health) else { return }
        UserDefaults.standard.set(kept, forKey: "samples")
        _ = await context.runBackgroundTask("nights")
      }
    }
    health.execute(query)
    health.enableBackgroundDelivery(for: sleep, frequency: .immediate) { _, _ in }
    observer = (query, context)
  }
}

/// The samples of the last day as JSON for `app.ts`.
@MainActor
private func read(_ sleep: HKCategoryType, from health: HKHealthStore) async throws -> String {
  let day = HKQuery.predicateForSamples(withStart: .now.addingTimeInterval(-86_400), end: nil)
  let found = try await HKSampleQueryDescriptor(
    predicates: [.categorySample(type: sleep, predicate: day)], sortDescriptors: []
  ).result(for: health)
  let rows = found.map {
    ["start": $0.startDate.timeIntervalSince1970, "end": $0.endDate.timeIntervalSince1970]
  }
  return String(decoding: try JSONSerialization.data(withJSONObject: rows), as: UTF8.self)
}
