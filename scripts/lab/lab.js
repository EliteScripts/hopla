"use strict";
const $ = id => document.getElementById(id);
const TOKEN = document.querySelector('meta[name="hopla-token"]').content;
const post = path => fetch(path, { method: "POST", headers: { "X-Hopla-Token": TOKEN } });

function li(cls, title, detail) {
  const n = document.createElement("li"), s = document.createElement("small");
  n.className = cls; n.textContent = title; s.textContent = detail; n.append(s); return n;
}

function render(s) {
  const measurable = s.bench.filter(b => b.state !== "blocked");
  $("verified").textContent = `${s.verified} / ${s.total}`;
  $("proven").textContent = `${measurable.filter(b => b.state === "done").length} / ${measurable.length}`;

  const m = s.machine, warn = [];
  if (!m.image) warn.push("bench image not pulled yet (first run downloads it)");
  if (m.governor !== "performance") warn.push(`CPU governor is '${m.governor}': for stable timings run 'sudo cpupower frequency-set -g performance', then '-g powersave' after`);
  if (m.load >= 1) warn.push(`load average ${m.load}: close heavy apps (browser, IDE) while measuring`);
  $("machine").hidden = !warn.length; $("machine").textContent = warn.join(". ") + ".";

  // To do: bench items not proven, then non-bench gates reported by the engine.
  const todo = [], done = [];
  s.bench.forEach(b => {
    const t = `Benchmark ${b.recipe} on ${b.project} (${b.scenario})`;
    const finished = b.state === "done" || b.state === "measured";
    (finished ? done : todo).push(li(b.state === "done" ? "ok" : b.state === "blocked" ? "blocked" : "", t, b.why));
  });
  s.recipes.forEach(r => {
    const other = r.blockers.filter(x => x.rule !== "HCS-040");
    if (r.status === "verified") done.push(li("ok", `${r.id} verified`, ""));
    other.forEach(x => todo.push(li("blocked", `${r.id}: ${x.rule}`, x.msg)));
  });
  s.drafts.forEach(d => todo.push(li("blocked", `Draft ${d}`, "from Codex: review the meaning, then move to catalog/recipes/")));
  if (!todo.length) todo.push(li("ok", "Nothing left", ""));
  if (!done.length) done.push(li("blocked", "Nothing proven yet", "Click Go benchmarks on a quiet machine"));
  $("todo").replaceChildren(...todo); $("done").replaceChildren(...done);

  $("refs").replaceChildren(...Object.entries(s.health).map(([k, h]) =>
    li(h.ok ? "ok" : "bad", k, h.checks.map(([name, ok, info]) => `${ok ? "✓" : "✕"} ${name}${info ? ` (${info})` : ""}`).join("  ·  "))));

  const j = s.job;
  $("go").disabled = j.running; $("stop").hidden = !j.running;
  $("current").textContent = j.current ? `Running ${j.current.recipe} on ${j.current.project}…` : "";
  const log = $("log"), atEnd = log.scrollTop + log.clientHeight >= log.scrollHeight - 4;
  log.textContent = j.log.join("\n") || "No run yet.";
  if (atEnd) log.scrollTop = log.scrollHeight;
}

async function refresh() {
  try { render(await (await fetch("/api/state")).json()); } catch (e) { $("current").textContent = "Lab server not reachable."; }
}
$("go").addEventListener("click", async () => { $("go").disabled = true; await post("/api/go"); refresh(); });
$("stop").addEventListener("click", async () => { await post("/api/stop"); refresh(); });
refresh(); setInterval(refresh, 3000);
