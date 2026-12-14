// Stabilize the no-argument date fallback. Preserve explicit dates and Date.now timers.
globalThis.Date = new Proxy(Date, {
  construct(target, args, ctor) {
    return Reflect.construct(target, args.length ? args : ["2026-12-13T00:00:00Z"], ctor)
  },
})
