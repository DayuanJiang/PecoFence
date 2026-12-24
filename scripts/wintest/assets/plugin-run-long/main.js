pf.show({ rows: [{ text: "ping.exe runs for a minute" }] });
pf.run("ping.exe", ["-n", "60", "127.0.0.3"]).catch(e => pf.show({ rows: [{ text: String(e) }] }));
