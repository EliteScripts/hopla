#!/usr/bin/env python3
"""Explainer video, one film per site language, from catalog evidence: slides.html -> PNG (headless Chromium) -> MP4 (ffmpeg).
Every figure on screen is read from catalog/evidence: nothing typed by hand.
Usage: python3 -I video/make.py [en fr de es]   (default: all; writes site/media/hopla-<lang>.mp4 and its poster)"""
import json, os, pathlib, shutil, subprocess, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
EV = ROOT / "catalog/evidence"
LANGS = ("en", "fr", "de", "es")
LANG = "fr"  # set by main() before each film


def ev(recipe, name, path=None):
    d = json.loads((path or EV / recipe / "bench" / name).read_text())
    c = d["comparison"]["recipe_vs_base"]
    return {"base": d["variants"]["base"]["benchmark"]["median_seconds"],
            "recipe": d["variants"]["recipe"]["benchmark"]["median_seconds"],
            "pct": c["delta_pct"], "sig": c["significant"], "runs": d["variants"]["base"]["benchmark"]["runs"]}


def num(x, n=1):
    s = f"{x:.{n}f}"
    return s if LANG == "en" else s.replace(".", ",")


def pct(x, n=1):
    """True minus sign; English writes no space before %."""
    return num(x, n).replace("-", "\u2212") + ("%" if LANG == "en" else "\u00a0%")


sc = {p: ev("rust-sccache-local", f"{p}-cold.json") for p in ["ripgrep@16.0.0", "typos@v1.53.0", "axum@axum-v0.8.9"]}
ci = ev("rust-ci-rust-cache", "typos@v1.53.0-ci.json")
scci = ev("rust-ci-sccache", "typos@v1.53.0-ci.json")


def bars(rows, unit="s"):
    mx = max(max(r["base"], r["recipe"]) for _, r in rows)
    out = []
    for name, r in rows:
        out.append(f"""<div class=row><div class=name>{name}</div><div class=bars>
<div class="bar base" style="width:{r['base']/mx*100:.1f}%"><span>{num(r['base'])} {unit}</span></div>
<div class="bar rec" style="width:{r['recipe']/mx*100:.1f}%"><span>{num(r['recipe'])} {unit}</span></div></div>
<div class=pct>{pct(r['pct'])}</div></div>""")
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
        labels += [(bx, by - 34, f"{num(r['base'], 0)} s", "v"), (sx + 16, sy + 22, f"{num(r['recipe'], 0)} s", "v s")]
        cx, _ = P(a + 1.15, -a + .5, 0)
        labels += [(cx, None, pct(r['pct'], 0), "p"), (cx, None, name, "n")]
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


# On-screen text per language. {ci_s}, {runs}, {ci_runs} and {hours} are filled from the evidence.
TEXT = {
"en": {
 "s1": "Every Rust developer waits for the compiler.",
 "s1a": "Dozens of <code>cargo build</code> runs a day.",
 "s1b": "In CI, every machine starts from scratch: <b>{ci_s} s</b> per build on typos, paid on every commit.",
 "s1c": "The settings that speed it up exist, but are rarely turned on.",
 "s2": "The fix: turn on the right settings once, already measured.",
 "once": "once", "then": "then, as before", "recipe": "recipe",
 "s2n": "The setting applies to cargo build, cargo run, cargo test, your IDE and your CI. Undone byte for byte.",
 "s3": "How it works",
 "audit": "Audit", "audit_d": "finds the useful recipes, changes nothing",
 "measure": "Measure", "measure_d": "the gain on your project, changes nothing",
 "apply": "Apply", "apply_d": "diff shown, build and tests checked",
 "undo": "Undo", "undo_d": "one command, byte for byte",
 "s3n": "Nothing to read, nothing to configure: the tool knows what to do and shows it first.",
 "s4": "A recipe is four proofs.",
 "src": "Source", "src_d": "exact quote from the official docs",
 "tested": "Tested", "tested_d": "applied and undone on test projects",
 "measured": "Measured", "measured_d": "isolated A/B on real projects",
 "reviewed": "Reviewed", "reviewed_d": "two reviews from different vendors, AI or human",
 "s4n": "The status is computed from the evidence. Recipes with no gain are published too.",
 "s5": "The result on your machine",
 "s5s": "Full build, compilation cache · median of {runs} alternating runs · offline container",
 "as_is": "as is", "with_hopla": "with hopla",
 "s6": "The result in CI: time, which is money.",
 "no_cache": "no cache", "s6l": "with the recipe · real GitHub machines, {ci_runs} jobs per variant",
 "s6m": "<b>{hours} hours</b> of CI saved every 1,000 builds (sccache on typos).",
 "s7": "Proof on your own project", "with_recipes": "with the recipes",
 "s7n": "Alternating clean builds, on your machine, with your code. Nothing is written. The figure you see is yours.",
 "s8": "Who is it for?",
 "solo": "Solo developer", "solo_d": "Less waiting on every build. Free: audit, measurement, apply, and the MCP server for your AI assistant.",
 "team": "Team", "team_d": "Minutes of CI saved on every commit, measured on real GitHub machines.",
 "s9": "Getting started takes a minute.",
 "c1": "what slows the build", "c2": "the gain, measured on your machine", "c3": "keep it, undoable",
 "s9n": "Free and open source: the tool, every recipe and every measurement, failures included.",
},
"fr": {
 "s1": "Chaque développeur Rust attend son compilateur.",
 "s1a": "Des dizaines de <code>cargo build</code> par jour.",
 "s1b": "En CI, chaque machine repart de zéro : <b>{ci_s} s</b> par build sur typos, payées à chaque commit.",
 "s1c": "Les réglages qui accélèrent existent, mais restent rarement activés.",
 "s2": "La solution : activer une fois les bons réglages, déjà mesurés.",
 "once": "une fois", "then": "ensuite, comme avant", "recipe": "recette",
 "s2n": "Le réglage vaut pour cargo build, cargo run, cargo test, votre IDE et votre CI. Annulable à l'octet près.",
 "s3": "Comment ça marche",
 "audit": "Audit", "audit_d": "trouve les recettes utiles, ne modifie rien",
 "measure": "Mesure", "measure_d": "le gain sur votre projet, ne modifie rien",
 "apply": "Application", "apply_d": "diff montré, build et tests vérifiés",
 "undo": "Retour", "undo_d": "en une commande, à l'octet près",
 "s3n": "Le développeur n'a rien à lire, rien à configurer : l'outil sait quoi faire et le montre avant.",
 "s4": "Une recette, c'est quatre preuves.",
 "src": "Source", "src_d": "citation exacte de la doc officielle",
 "tested": "Testée", "tested_d": "appliquée et annulée sur des projets témoins",
 "measured": "Mesurée", "measured_d": "A/B isolé sur de vrais projets",
 "reviewed": "Relue", "reviewed_d": "deux relectures de fournisseurs distincts, IA ou humain",
 "s4n": "Le statut est calculé à partir des preuves. Les recettes sans gain sont publiées aussi.",
 "s5": "Le résultat sur votre poste",
 "s5s": "Build complet, cache de compilation · médiane de {runs} mesures alternées · conteneur hors réseau",
 "as_is": "tel quel", "with_hopla": "avec hopla",
 "s6": "Le résultat en CI : du temps, donc de l'argent.",
 "no_cache": "sans cache", "s6l": "avec la recette · machines GitHub réelles, {ci_runs} jobs par variante",
 "s6m": "<b>{hours} heures</b> de CI économisées tous les 1\u00a0000 builds (sccache sur typos).",
 "s7": "La preuve sur votre propre projet", "with_recipes": "avec les recettes",
 "s7n": "Builds propres alternés, sur votre machine, avec votre code. Rien n'est écrit. Le chiffre qui s'affiche est le vôtre.",
 "s8": "Pour qui ?",
 "solo": "Développeur solo", "solo_d": "Moins d'attente à chaque build. Gratuit : audit, mesure, application, et le MCP pour votre assistant IA.",
 "team": "Équipe", "team_d": "Des minutes de CI en moins à chaque commit, mesurées sur des machines GitHub réelles.",
 "s9": "Commencer prend une minute.",
 "c1": "ce qui ralentit le build", "c2": "le gain, mesuré chez vous", "c3": "le garder, annulable",
 "s9n": "Gratuit et open source : l'outil, toutes les recettes et toutes les mesures, échecs compris.",
},
"de": {
 "s1": "Wer in Rust entwickelt, wartet auf den Compiler.",
 "s1a": "Dutzende <code>cargo build</code> am Tag.",
 "s1b": "In der CI fängt jede Maschine bei null an: <b>{ci_s} s</b> pro Build bei typos, bei jedem Commit bezahlt.",
 "s1c": "Die Einstellungen, die beschleunigen, gibt es, aber sie sind selten aktiviert.",
 "s2": "Die Lösung: die richtigen Einstellungen einmal aktivieren, bereits gemessen.",
 "once": "einmal", "then": "danach wie gewohnt", "recipe": "rezept",
 "s2n": "Die Einstellung gilt für cargo build, cargo run, cargo test, Ihre IDE und Ihre CI. Byte für Byte rücknehmbar.",
 "s3": "So funktioniert es",
 "audit": "Audit", "audit_d": "findet die passenden Rezepte, ändert nichts",
 "measure": "Messung", "measure_d": "der Gewinn an Ihrem Projekt, ändert nichts",
 "apply": "Anwenden", "apply_d": "Diff gezeigt, Build und Tests geprüft",
 "undo": "Rücknahme", "undo_d": "ein Befehl, Byte für Byte",
 "s3n": "Nichts zu lesen, nichts zu konfigurieren: Das Werkzeug weiß, was zu tun ist, und zeigt es vorher.",
 "s4": "Ein Rezept, das sind vier Nachweise.",
 "src": "Quelle", "src_d": "wörtliches Zitat aus der offiziellen Doku",
 "tested": "Getestet", "tested_d": "angewendet und zurückgenommen an Testprojekten",
 "measured": "Gemessen", "measured_d": "isolierter A/B-Vergleich an echten Projekten",
 "reviewed": "Geprüft", "reviewed_d": "zwei Prüfungen verschiedener Anbieter, KI oder Mensch",
 "s4n": "Der Status wird aus den Nachweisen berechnet. Rezepte ohne Gewinn werden ebenfalls veröffentlicht.",
 "s5": "Das Ergebnis auf Ihrem Rechner",
 "s5s": "Kompletter Build, Compiler-Cache · Median aus {runs} abwechselnden Läufen · Container ohne Netz",
 "as_is": "unverändert", "with_hopla": "mit hopla",
 "s6": "Das Ergebnis in der CI: Zeit, also Geld.",
 "no_cache": "ohne Cache", "s6l": "mit dem Rezept · echte GitHub-Maschinen, {ci_runs} Jobs je Variante",
 "s6m": "<b>{hours} Stunden</b> CI gespart pro 1000 Builds (sccache bei typos).",
 "s7": "Der Nachweis an Ihrem eigenen Projekt", "with_recipes": "mit den Rezepten",
 "s7n": "Abwechselnde saubere Builds, auf Ihrem Rechner, mit Ihrem Code. Nichts wird geschrieben. Die angezeigte Zahl ist Ihre.",
 "s8": "Für wen?",
 "solo": "Allein entwickeln", "solo_d": "Weniger Warten bei jedem Build. Kostenlos: Audit, Messung, Anwenden und der MCP-Server für Ihren KI-Assistenten.",
 "team": "Im Team", "team_d": "Minuten weniger CI bei jedem Commit, gemessen auf echten GitHub-Maschinen.",
 "s9": "Der Einstieg dauert eine Minute.",
 "c1": "was den Build bremst", "c2": "der Gewinn, bei Ihnen gemessen", "c3": "behalten, rücknehmbar",
 "s9n": "Kostenlos und Open Source: das Werkzeug, alle Rezepte und alle Messungen, Fehlschläge inklusive.",
},
"es": {
 "s1": "Quien programa en Rust espera al compilador.",
 "s1a": "Decenas de <code>cargo build</code> al día.",
 "s1b": "En CI, cada máquina empieza de cero: <b>{ci_s} s</b> por build en typos, que pagas en cada commit.",
 "s1c": "Los ajustes que aceleran existen, pero casi nunca se activan.",
 "s2": "La solución: activar una vez los ajustes adecuados, ya medidos.",
 "once": "una vez", "then": "después, como siempre", "recipe": "receta",
 "s2n": "El ajuste vale para cargo build, cargo run, cargo test, tu IDE y tu CI. Se deshace byte a byte.",
 "s3": "Cómo funciona",
 "audit": "Auditoría", "audit_d": "encuentra las recetas útiles, no cambia nada",
 "measure": "Medición", "measure_d": "la ganancia en tu proyecto, no cambia nada",
 "apply": "Aplicación", "apply_d": "diff a la vista, build y tests comprobados",
 "undo": "Vuelta atrás", "undo_d": "un comando, byte a byte",
 "s3n": "Nada que leer, nada que configurar: la herramienta sabe qué hacer y te lo muestra antes.",
 "s4": "Una receta son cuatro pruebas.",
 "src": "Fuente", "src_d": "cita exacta de la documentación oficial",
 "tested": "Probada", "tested_d": "aplicada y deshecha en proyectos de prueba",
 "measured": "Medida", "measured_d": "A/B aislado en proyectos reales",
 "reviewed": "Revisada", "reviewed_d": "dos revisiones de proveedores distintos, IA o humano",
 "s4n": "El estado se calcula a partir de las pruebas. Las recetas sin ganancia también se publican.",
 "s5": "El resultado en tu máquina",
 "s5s": "Build completo, caché de compilación · mediana de {runs} ejecuciones alternas · contenedor sin red",
 "as_is": "tal cual", "with_hopla": "con hopla",
 "s6": "El resultado en CI: tiempo, es decir, dinero.",
 "no_cache": "sin caché", "s6l": "con la receta · máquinas reales de GitHub, {ci_runs} jobs por variante",
 "s6m": "<b>{hours} horas</b> de CI ahorradas cada 1000 builds (sccache en typos).",
 "s7": "La prueba en tu propio proyecto", "with_recipes": "con las recetas",
 "s7n": "Builds limpios alternos, en tu máquina, con tu código. No se escribe nada. La cifra que ves es la tuya.",
 "s8": "¿Para quién?",
 "solo": "Por tu cuenta", "solo_d": "Menos espera en cada build. Gratis: auditoría, medición, aplicación y el servidor MCP para tu asistente de IA.",
 "team": "En equipo", "team_d": "Minutos de CI menos en cada commit, medidos en máquinas reales de GitHub.",
 "s9": "Empezar lleva un minuto.",
 "c1": "lo que frena el build", "c2": "la ganancia, medida en tu máquina", "c3": "conservarla, reversible",
 "s9n": "Gratis y open source: la herramienta, todas las recetas y todas las mediciones, fallos incluidos.",
},
}


def slides(L):
    """(seconds on screen, html) for each slide, in the language of L."""
    v = {"ci_s": num(scci["base"], 0), "runs": sc["ripgrep@16.0.0"]["runs"], "ci_runs": ci["runs"], "hours": num(hours_1000, 0)}
    T = lambda k: L[k].format(**v)
    return [
(9, f"""<h2>{T('s1')}</h2>
<div class=split>{ico("clock", "huge")}<ul class=big>
<li>{T('s1a')}</li>
<li>{T('s1b')}</li>
<li>{T('s1c')}</li></ul></div>"""),
(9, f"""<h2>{T('s2')}</h2>
<div class=swap><div class=term><span class=dim>{T('once')}</span>$ hopla apply &lt;{T('recipe')}&gt; --yes</div>
<svg class=arrow big viewBox="0 0 60 40"><path d="M4 20h46M38 8l14 12-14 12"/></svg>
<div class="term ok"><span class=dim>{T('then')}</span>$ cargo build</div></div>
<p class=note>{T('s2n')}</p>"""),
(10, f"""<h2>{T('s3')}</h2>
{flow([("search", T('audit'), T('audit_d')), ("chart", T('measure'), T('measure_d')), ("bolt", T('apply'), T('apply_d')), ("undo", T('undo'), T('undo_d'))])}
<p class=note>{T('s3n')}</p>"""),
(11, f"""<h2>{T('s4')}</h2>
{flow([("quote", T('src'), T('src_d')), ("flask", T('tested'), T('tested_d')), ("chart", T('measured'), T('measured_d')), ("eyes", T('reviewed'), T('reviewed_d'))])}
<p class=note>{T('s4n')}</p>"""),
(11, f"""<h2>{T('s5')}</h2>
<p class=sub>{T('s5s')}</p>
{iso([('ripgrep', sc['ripgrep@16.0.0']), ('typos', sc['typos@v1.53.0']), ('axum', sc['axum@axum-v0.8.9'])])}
<div class=legend><i class="sw base"></i>{T('as_is')} <i class="sw rec"></i>{T('with_hopla')}</div>"""),
(11, f"""<h2>{T('s6')}</h2>
<div class=legend><i class="sw base"></i>{T('no_cache')} <i class="sw rec"></i>{T('s6l')}</div>
{bars([('rust-cache', ci), ('sccache', scci)])}
<div class=money>{ico("cloud")}<p>{T('s6m')}</p></div>"""),
(10, f"""<h2>{T('s7')}</h2>
<div class=lanes>
<div class=lane><b>{T('as_is')}</b><i class=g></i><i class=g></i><i class=g></i></div>
<div class=lane><b>{T('with_recipes')}</b><i class=v></i><i class=v></i><i class=v></i></div></div>
<div class=term>$ hopla compare --runs 3</div>
<p class=note>{T('s7n')}</p>"""),
(10, f"""<h2>{T('s8')}</h2><div class=cols2>
<div class=card>{ico("user")}<b>{T('solo')}</b><p>{T('solo_d')}</p></div>
<div class=card>{ico("team")}<b>{T('team')}</b><p>{T('team_d')}</p></div></div>"""),
(10, f"""<h2>{T('s9')}</h2>
<div class=term3><div>$ hopla audit<span>{T('c1')}</span></div>
<div>$ hopla compare<span>{T('c2')}</span></div>
<div>$ hopla apply &lt;{T('recipe')}&gt;<span>{T('c3')}</span></div></div>
<p class=note>{T('s9n')}</p>"""),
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
    global LANG
    langs = sys.argv[1:] or list(LANGS)
    if bad := [x for x in langs if x not in LANGS]:
        sys.exit(f"unknown language: {' '.join(bad)} (choose from: {' '.join(LANGS)})")
    ff, chrome = shutil.which("ffmpeg"), shutil.which("chromium")
    if not ff or not chrome:
        sys.exit("needs ffmpeg and chromium")
    for LANG in langs:
        film(ff, chrome, ROOT / f"site/media/hopla-{LANG}.mp4")


def film(ff, chrome, dest):
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t)
        lst = []
        for i, (secs, body) in enumerate(slides(TEXT[LANG])):
            html = t / f"s{i:02}.html"
            html.write_text(f"<!doctype html><html lang={LANG}><meta charset=utf-8><style>{CSS}</style><body>{body}</body></html>", encoding="utf-8")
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
        dest.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([ff, "-y", "-loglevel", "error", *inputs, "-filter_complex", ";".join(filt), "-map", "[out]",
                        "-r", "30", "-c:v", "libx264", "-preset", "slow", "-crf", "22", "-movflags", "+faststart", str(dest)], check=True)
        # Poster = first slide.
        shutil.copy(lst[0][0], dest.with_name(dest.stem + "-poster.png"))
    print(f"wrote {dest.relative_to(ROOT)}")


main()
