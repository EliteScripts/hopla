#!/usr/bin/env python3
"""Explainer video, middle part (FR), from catalog evidence; opening and closing shots are made separately: slides.html -> PNG (headless Chromium) -> MP4 (ffmpeg).
Every figure on screen is read from catalog/evidence: nothing typed by hand.
Usage: python3 -I video/make.py [out.mp4]"""
import json, os, pathlib, shutil, subprocess, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
EV = ROOT / "catalog/evidence"
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "site/media/hopla-fr.mp4"


def ev(recipe, name, path=None):
    d = json.loads((path or EV / recipe / "bench" / name).read_text())
    c = d["comparison"]["recipe_vs_base"]
    return {"base": d["variants"]["base"]["benchmark"]["median_seconds"],
            "recipe": d["variants"]["recipe"]["benchmark"]["median_seconds"],
            "pct": c["delta_pct"], "sig": c["significant"], "runs": d["variants"]["base"]["benchmark"]["runs"]}


def fr(x, n=1):
    return f"{x:.{n}f}".replace(".", ",")


sc = {p: ev("rust-sccache-local", f"{p}-cold.json") for p in ["ripgrep@16.0.0", "typos@v1.53.0", "axum@axum-v0.8.9"]}
ci = ev("rust-ci-rust-cache", "typos@v1.53.0-ci.json")
scci = ev("rust-ci-sccache", "typos@v1.53.0-ci.json")


def bars(rows, unit="s"):
    mx = max(max(r["base"], r["recipe"]) for _, r in rows)
    out = []
    for name, r in rows:
        out.append(f"""<div class=row><div class=name>{name}</div><div class=bars>
<div class="bar base" style="width:{r['base']/mx*100:.1f}%"><span>{fr(r['base'])} {unit}</span></div>
<div class="bar rec" style="width:{r['recipe']/mx*100:.1f}%"><span>{fr(r['recipe'])} {unit}</span></div></div>
<div class=pct>{fr(r['pct']).replace("-", "−")} %</div></div>""")
    return "\n".join(out)


def iso(rows):
    """Isometric before/after prisms (grey / green), each pair scaled to its own as-is time."""
    CX, CY, HZ, H = 46, 27, 44, 6
    P = lambda x, y, z: ((x - y) * CX, (x + y) * CY - z * HZ)
    shapes, labels, pts = [], [], []
    def poly(cls, *v):
        q = [P(*a) for a in v]; pts.extend(q)
        shapes.append(f'<polygon class="{cls}" points="{" ".join(f"{x:.1f},{y:.1f}" for x, y in q)}"/>')
    def prism(x, y, h, c):
        poly(c + " l", (x, y + 1, 0), (x + 1, y + 1, 0), (x + 1, y + 1, h), (x, y + 1, h))
        poly(c + " r", (x + 1, y, 0), (x + 1, y + 1, 0), (x + 1, y + 1, h), (x + 1, y, h))
        poly(c + " t", (x, y, h), (x + 1, y, h), (x + 1, y + 1, h), (x, y + 1, h))
    for i, (name, r) in enumerate(rows):
        a, h2 = i * 3.6, H * r["recipe"] / r["base"]
        poly("fl", (a - .35, -a - .35, 0), (a + 2.6, -a - .35, 0), (a + 2.6, -a + 1.35, 0), (a - .35, -a + 1.35, 0))
        prism(a, -a, H, "b"); prism(a + 1.3, -a, h2, "g")
        bx, by = P(a + .5, -a + .5, H); gx, gy = P(a + 1.8, -a + .5, h2)
        sx, sy = P(a + 2.3, -a, h2)  # côté droit du prisme vert : l'étiquette ne chevauche plus le gris
        labels += [(bx, by - 34, f"{fr(r['base'], 0)} s", "v"), (sx + 16, sy + 22, f"{fr(r['recipe'], 0)} s", "v s")]
        cx, _ = P(a + 1.15, -a + .5, 0)
        labels += [(cx, None, f"{fr(r['pct'], 0).replace('-', '−')} %", "p"), (cx, None, name, "n")]
    base = max(y for _, y in pts) + 70
    txt = []
    for x, y, t, c in labels:
        yy = y if y is not None else base + (0 if c == "p" else 52)
        pts.extend([(x - 150, yy - 50), (x + 150, yy + 14)])
        txt.append(f'<text class="{c}" x="{x:.1f}" y="{yy:.1f}">{t}</text>')
    x0, y0 = min(x for x, _ in pts), min(y for _, y in pts)
    w, h = max(x for x, _ in pts) - x0, max(y for _, y in pts) - y0
    return f'<svg class=iso viewBox="{x0:.0f} {y0:.0f} {w:.0f} {h:.0f}">{"".join(shapes)}{"".join(txt)}</svg>'


saved_ci = scci["base"] - scci["recipe"]  # seconds saved per CI build, sccache recipe on typos
hours_1000 = saved_ci * 1000 / 3600

# Icons (stroke drawings, 64x64 viewBox).
I = {
 "code": '<path d="M22 20 10 32l12 12M42 20l12 12-12 12M36 14 28 50"/>',
 "search": '<circle cx="28" cy="28" r="14"/><path d="m39 39 13 13"/>',
 "book": '<path d="M10 14h18a6 6 0 0 1 6 6v32a5 5 0 0 0-5-5H10zM54 14H38a4 4 0 0 0-4 4"/><path d="M54 14v33H39a5 5 0 0 0-5 5"/>',
 "bolt": '<path d="M36 6 14 36h16l-4 22 22-30H32z"/>',
 "undo": '<path d="M18 26h22a12 12 0 0 1 0 24H22"/><path d="m26 16-10 10 10 10"/>',
 "quote": '<path d="M12 40c0-12 4-18 12-22M34 40c0-12 4-18 12-22"/><circle cx="18" cy="42" r="6"/><circle cx="40" cy="42" r="6"/>',
 "flask": '<path d="M24 8h16M28 8v16L14 50a4 4 0 0 0 4 6h28a4 4 0 0 0 4-6L36 24V8"/><path d="M20 40h24"/>',
 "chart": '<path d="M10 54h46"/><path d="M16 54V34h8v20M30 54V20h8v34M44 54V40h8v14"/>',
 "eyes": '<circle cx="22" cy="32" r="10"/><circle cx="42" cy="32" r="10"/><circle cx="22" cy="32" r="3" class=f /><circle cx="42" cy="32" r="3" class=f />',
 "user": '<circle cx="32" cy="22" r="10"/><path d="M12 56c2-12 10-18 20-18s18 6 20 18"/>',
 "team": '<circle cx="22" cy="24" r="8"/><circle cx="44" cy="24" r="8"/><path d="M6 54c1-10 7-15 16-15s15 5 16 15M30 46c2-5 7-8 14-8 9 0 15 5 16 16"/>',
 "clock": '<circle cx="32" cy="34" r="22"/><path d="M32 22v12l9 6M26 6h12"/>',
 "cloud": '<path d="M18 46a10 10 0 0 1-1-20 14 14 0 0 1 27-3 10 10 0 0 1 3 23z"/>',
}
ico = lambda k, cls="": f'<svg class="ico {cls}" viewBox="0 0 64 64">{I[k]}</svg>'

def flow(steps):
    """Horizontal pipeline: icon, title, line under it, arrows between."""
    out = []
    for i, (k, t, d) in enumerate(steps):
        if i: out.append('<svg class=arrow viewBox="0 0 60 40"><path d="M4 20h46M38 8l14 12-14 12"/></svg>')
        out.append(f'<div class=node>{ico(k)}<b>{t}</b><span>{d}</span></div>')
    return f'<div class=flow>{"".join(out)}</div>'


# Middle of the film only: the opening and closing shots (name, logo) are made separately.
# (seconds on screen, html)
SLIDES = [
(9, f"""<h2>Chaque développeur Rust attend son compilateur.</h2>
<div class=split>{ico("clock", "huge")}<ul class=big>
<li>Des dizaines de <code>cargo build</code> par jour.</li>
<li>En CI, chaque machine repart de zéro : <b>{fr(scci['base'], 0)} s</b> par build sur typos, payées à chaque commit.</li>
<li>Les réglages qui accélèrent existent, mais restent rarement activés.</li></ul></div>"""),
(9, f"""<h2>La solution : activer une fois les bons réglages, déjà mesurés.</h2>
<div class=swap><div class=term><span class=dim>une fois</span>$ hopla apply &lt;recette&gt; --yes</div>
<svg class=arrow big viewBox="0 0 60 40"><path d="M4 20h46M38 8l14 12-14 12"/></svg>
<div class="term ok"><span class=dim>ensuite, comme avant</span>$ cargo build</div></div>
<p class=note>Le réglage vaut pour cargo build, cargo run, cargo test, votre IDE et votre CI. Annulable à l'octet près.</p>"""),
(10, f"""<h2>Comment ça marche</h2>
{flow([("search", "Audit", "trouve les recettes utiles, ne modifie rien"), ("chart", "Mesure", "le gain sur votre projet, ne modifie rien"), ("bolt", "Application", "diff montré, build et tests vérifiés"), ("undo", "Retour", "en une commande, à l'octet près")])}
<p class=note>Le développeur n'a rien à lire, rien à configurer : l'outil sait quoi faire et le montre avant.</p>"""),
(11, f"""<h2>Une recette, c'est quatre preuves.</h2>
{flow([("quote", "Source", "citation exacte de la doc officielle"), ("flask", "Testée", "appliquée et annulée sur des projets témoins"), ("chart", "Mesurée", "A/B isolé sur de vrais projets"), ("eyes", "Relue", "par deux relecteurs indépendants")])}
<p class=note>Le statut est calculé à partir des preuves. Les recettes sans gain sont publiées aussi.</p>"""),
(11, f"""<h2>Le résultat sur votre poste</h2>
<p class=sub>Build complet, cache de compilation · médiane de {sc['ripgrep@16.0.0']['runs']} mesures alternées · conteneur hors réseau</p>
{iso([('ripgrep', sc['ripgrep@16.0.0']), ('typos', sc['typos@v1.53.0']), ('axum', sc['axum@axum-v0.8.9'])])}
<div class=legend><i class="sw base"></i>tel quel <i class="sw rec"></i>avec hopla</div>"""),
(11, f"""<h2>Le résultat en CI : du temps, donc de l'argent.</h2>
<div class=legend><i class="sw base"></i>sans cache <i class="sw rec"></i>avec la recette · machines GitHub réelles, {ci['runs']} jobs par variante</div>
{bars([('rust-cache', ci), ('sccache', scci)])}
<div class=money>{ico("cloud")}<p><b>{fr(hours_1000, 0)} heures</b> de CI économisées tous les 1 000 builds (sccache sur typos).</p></div>"""),
(10, """<h2>La preuve sur votre propre projet</h2>
<div class=lanes>
<div class=lane><b>tel quel</b><i class=g></i><i class=g></i><i class=g></i></div>
<div class=lane><b>avec les recettes</b><i class=v></i><i class=v></i><i class=v></i></div></div>
<div class=term>$ hopla compare --runs 3</div>
<p class=note>Builds propres alternés, sur votre machine, avec votre code. Rien n'est écrit. Le chiffre qui s'affiche est le vôtre.</p>"""),
(10, f"""<h2>Pour qui ?</h2><div class=cols2>
<div class=card>{ico("user")}<b>Développeur solo</b><p>Moins d'attente à chaque build. Gratuit : audit, mesure, application, et le MCP pour votre assistant IA.</p></div>
<div class=card>{ico("team")}<b>Équipe</b><p>Des minutes de CI en moins à chaque commit, mesurées sur des machines GitHub réelles.</p></div></div>"""),
(10, """<h2>Commencer prend une minute.</h2>
<div class=term3><div>$ hopla audit<span>ce qui ralentit le build</span></div>
<div>$ hopla compare<span>le gain, mesuré chez vous</span></div>
<div>$ hopla apply &lt;recette&gt;<span>le garder, annulable</span></div></div>
<p class=note>Gratuit : les recettes de base prouvées, l'audit, la mesure et le MCP. Premium : les nouvelles recettes dès qu'elles sont prouvées.</p>"""),
]

CSS = """
*{box-sizing:border-box;margin:0}
html,body{width:1920px;height:1080px;overflow:hidden}
body{background:#f4f6f9;color:#152033;font-family:"Noto Sans","DejaVu Sans",sans-serif;padding:110px 150px;display:flex;flex-direction:column;justify-content:center}
code,pre{font-family:"JetBrainsMono NFM","Noto Sans Mono",monospace}
h1{font-size:76px;line-height:1.15;font-weight:700;letter-spacing:-1px}
h2{font-size:64px;font-weight:700;margin-bottom:56px;letter-spacing:-.5px}
.hero{border-left:14px solid #2a55a5;padding-left:64px}
.logo{font-size:40px;font-weight:800;color:#2a55a5;letter-spacing:6px;margin-bottom:36px}
.lead{font-size:38px;color:#5a6675;margin-top:40px}
.sub{font-size:30px;color:#5a6675;margin:-36px 0 34px}
.note{font-size:34px;color:#5a6675;margin-top:52px;max-width:1500px;line-height:1.4}
ul.big{font-size:42px;line-height:1.45;padding-left:40px}ul.big li{margin-bottom:26px}ul.big li::marker{color:#2a55a5}
code{background:#fff;border:2px solid #d5dce3;border-radius:10px;padding:2px 14px}
.cols3{display:grid;grid-template-columns:repeat(3,1fr);gap:40px}
.card{background:#fff;border:2px solid #d5dce3;border-radius:16px;padding:44px}
.card b{font-size:44px;color:#2a55a5;display:block;margin-bottom:20px}.card p{font-size:34px;line-height:1.4;color:#18212c}
ol.steps,ol.ladder{list-style:none;padding:0;counter-reset:s}
ol.steps li,ol.ladder li{counter-increment:s;display:grid;grid-template-columns:90px 560px 1fr;align-items:center;font-size:38px;margin-bottom:34px}
ol.steps li::before,ol.ladder li::before{content:counter(s);width:68px;height:68px;border-radius:50%;background:#2a55a5;color:#fff;font-weight:700;display:flex;align-items:center;justify-content:center;font-size:34px}
ol.steps code{font-size:36px;justify-self:start}
ol.steps span,ol.ladder span{color:#5a6675}
ol.ladder li{grid-template-columns:90px 420px 1fr}ol.ladder b{font-size:42px}
pre.diff{background:#18212c;color:#e6eaef;border-radius:16px;padding:50px 56px;font-size:36px;line-height:1.6}
.diff .add{color:#4cb985;font-weight:700}.diff .ctx{color:#9aa6b3}
.legend{font-size:30px;color:#5a6675;margin-bottom:34px;display:flex;align-items:center;gap:16px}
.sw{display:inline-block;width:34px;height:24px;border-radius:5px;margin-left:24px}.sw:first-child{margin-left:0}
.sw.base,.bar.base{background:#8a97a6}.sw.rec,.bar.rec{background:#17795a}
.row{display:grid;grid-template-columns:300px 1fr 300px;align-items:center;margin-bottom:44px}
.name{font-size:40px;font-weight:700}
.bars{display:flex;flex-direction:column;gap:12px}
.bar{height:58px;border-radius:8px;display:flex;align-items:center;min-width:170px}
.bar span{color:#fff;font-size:30px;font-weight:700;padding-left:20px;white-space:nowrap}
.pct{font-size:54px;font-weight:800;color:#1e7a4e;text-align:right;white-space:nowrap}

.split{display:grid;grid-template-columns:260px 1fr;gap:70px;align-items:center}
.ico{width:120px;height:120px;fill:none;stroke:#2a55a5;stroke-width:3.2;stroke-linecap:round;stroke-linejoin:round}
.ico .f,.ico.f{fill:#2a55a5}.ico.huge{width:240px;height:240px;stroke-width:2.6}
.flow{display:flex;align-items:flex-start;gap:18px}
.node{flex:1;display:flex;flex-direction:column;align-items:center;text-align:center;background:#fff;border:2px solid #d6dde7;border-radius:22px;padding:44px 26px}
.node b{font-size:42px;margin:22px 0 12px}.node span{font-size:29px;color:#576378;line-height:1.35}
.arrow{width:70px;flex:none;align-self:center;fill:none;stroke:#9aa6b6;stroke-width:4;stroke-linecap:round;stroke-linejoin:round}
.swap{display:flex;align-items:center;gap:40px;margin:20px 0 10px}.swap .arrow{width:120px;flex:none}.swap .term{font-size:46px;padding:44px 48px;white-space:nowrap}
.term{background:#0f1724;color:#d5deea;font-family:"Noto Sans Mono",monospace;font-size:54px;border-radius:20px;padding:48px 60px;display:flex;flex-direction:column;gap:14px}
.term.ok{box-shadow:0 0 0 6px #17795a}.term .dim{font-size:26px;color:#8796ab;font-family:"Noto Sans",sans-serif}
.term3{background:#0f1724;color:#d5deea;font-family:"Noto Sans Mono",monospace;font-size:50px;border-radius:20px;padding:50px 64px;display:grid;gap:26px}
.term3 span{font-family:"Noto Sans",sans-serif;font-size:32px;color:#8796ab;margin-left:40px}
svg.iso{display:block;width:100%;height:600px}
.iso .b.t{fill:#c3ccd8}.iso .b.l{fill:#a3afbf}.iso .b.r{fill:#8794a6}
.iso .g.t{fill:#5fc89a}.iso .g.l{fill:#23935f}.iso .g.r{fill:#187448}.iso .fl{fill:#d6dde7;opacity:.6}
.iso text{text-anchor:middle;font-family:"Noto Sans",sans-serif;fill:#152033}
.iso .v{font-size:30px;fill:#576378}.iso .v.s{text-anchor:start;fill:#17795a;font-weight:700}.iso .p{font-size:52px;font-weight:800;fill:#17795a}.iso .n{font-size:34px;font-weight:700}
.money{display:flex;align-items:center;gap:40px;margin-top:30px;background:#fff;border:2px solid #d6dde7;border-left:12px solid #17795a;border-radius:18px;padding:30px 44px}
.money p{font-size:40px}.money b{color:#17795a}
.lanes{display:grid;gap:26px;margin-bottom:44px}
.lane{display:grid;grid-template-columns:330px repeat(3,1fr);gap:22px;align-items:center}
.lane b{font-size:40px;font-family:"Noto Sans Mono",monospace}
.lane i{height:70px;border-radius:12px}.lane .g{background:#9aa6b6}.lane .v{background:#17795a;width:42%}
.cols2{display:grid;grid-template-columns:1fr 1fr;gap:50px}
.cols2 .card{display:flex;flex-direction:column;gap:6px}
"""


def main():
    ff, chrome = shutil.which("ffmpeg"), shutil.which("chromium")
    if not ff or not chrome:
        sys.exit("needs ffmpeg and chromium")
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t)
        lst = []
        for i, (secs, body) in enumerate(SLIDES):
            html = t / f"s{i:02}.html"
            html.write_text(f"<!doctype html><html lang=fr><meta charset=utf-8><style>{CSS}</style><body>{body}</body></html>", encoding="utf-8")
            png = t / f"s{i:02}.png"
            # Own throwaway profile: never the user's browser profile.
            subprocess.run([chrome, "--headless=new", "--disable-gpu", f"--user-data-dir={t/'prof'}",
                            "--hide-scrollbars", "--window-size=1920,1080", "--force-device-scale-factor=1",
                            f"--screenshot={png}", html.as_uri()], check=True, capture_output=True, timeout=60)
            lst.append((png, secs))
        # Fade between slides: each slide becomes a clip, then xfade chain.
        fade = 0.6
        inputs, filt, prev, off = [], [], "[0:v]", 0.0
        for i, (png, secs) in enumerate(lst):
            inputs += ["-loop", "1", "-t", str(secs), "-i", str(png)]
        for i in range(1, len(lst)):
            off += lst[i - 1][1] - fade
            out = f"[v{i}]"
            filt.append(f"{prev}[{i}:v]xfade=transition=fade:duration={fade}:offset={off:.2f}{out}")
            prev = out
        filt.append(f"{prev}format=yuv420p[out]")
        OUT.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([ff, "-y", "-loglevel", "error", *inputs, "-filter_complex", ";".join(filt), "-map", "[out]",
                        "-r", "30", "-c:v", "libx264", "-preset", "slow", "-crf", "22", "-movflags", "+faststart", str(OUT)], check=True)
        # Poster = first slide.
        shutil.copy(lst[0][0], OUT.with_suffix(".jpg").with_name(OUT.stem + "-poster.png"))
    print(f"wrote {OUT.relative_to(ROOT) if OUT.is_relative_to(ROOT) else OUT}")


main()
