// Both JS runtimes use this registry. The host owns call IDs and routing.
(send => {
  function jsonValue(_key, value) {
    const type = typeof value;
    if (type === "undefined" || type === "function" || type === "symbol" ||
        (type === "number" && !Number.isFinite(value)))
      throw new TypeError("A plugin method must return JSON");
    return value;
  }
  const handlers = new Map();
  const api = Object.freeze({
    handle(name, fn) {
      if (typeof name !== "string" || typeof fn !== "function" || handlers.has(name))
        throw new TypeError("Expected a unique method name and a function");
      handlers.set(name, fn);
    }
  });
  async function dispatch(id, name, args, live) {
    let answer;
    if (!handlers.has(name)) {
      answer = { status: "not_ready" };
    } else {
      try {
        const result = await handlers.get(name)(args);
        answer = result === undefined ? { status: "invalid_result" } : { status: "ok", result };
      } catch (error) {
        answer = { status: "error", code: "handler_error", message: "Plugin method failed" };
        // JavaScript lets a handler reject with any value, even one that cannot be stringified.
        try { if (error?.code) answer.code = String(error.code).slice(0, 128); } catch (_) {}
        try { answer.message = String(error?.message ?? error).slice(0, 1024); } catch (_) {}
      }
    }
    if (live && !live()) return;
    try {
      if (send(id, JSON.stringify(answer, jsonValue))) return;
    } catch (_) { /* cyclic values and other JSON encoding failures */ }
    send(id, '{"status":"invalid_result"}');
  }
  return { api, dispatch };
})
