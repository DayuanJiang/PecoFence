// Installed by both bridges.
((call) => {
  async function read(file) {
    const parts = [];
    try {
      for (;;) {
        const part = await call("transfer.next", [file.id, parts.length]);
        if (part === null) return parts;
        parts.push(part);
      }
    } catch (e) {
      await call("transfer.abort", [file.id]).catch(() => {});
      throw e;
    }
  }
  async function write(file, input) {
    // Accept fragments of one encoding, and independently padded blocks.
    let rest = "", index = 0;
    const append = part => call("transfer.append", [file.id, index++, part]);
    try {
      if (typeof input === "string") input = [input];
      if (!Array.isArray(input)) throw new TypeError("Expected Base64 text or its parts");
      for (const item of input) {
        if (typeof item !== "string") throw new TypeError("Expected Base64 text");
        for (let i = 0; i < item.length; i += 262144) {
          rest += item.slice(i, i + 262144);
          const n = rest.length - rest.length % 4;
          if (n) await append(rest.slice(0, n));
          rest = rest.slice(n);
        }
      }
      if (rest) throw new TypeError("Incomplete Base64");
      return await call("transfer.finish", [file.id, index]);
    } catch (e) {
      await call("transfer.abort", [file.id]).catch(() => {});
      throw e;
    }
  }
  const pictures = {
    async writeImage(name, input) { return write(await call("image.start", [name]), input); },
    async readImage(name) { return read(await call("image.read", [name])); }
  };
  return { pictures };
})
