"""Build a standalone offline report from recorded PICO Emulator data."""

import base64
import csv
import json
import statistics
import sys
from pathlib import Path

from analyze import analyze
from compare import ARCHIVE, CASES, TITLES, compare, read_csv, repeats, spikes

root = Path(sys.argv[1])
data = []
for key, title in [
    ("720p24", "720p · 24 fps"),
    ("1080p30", "1080p · 30 fps"),
    ("2160p24", "4K · 24 fps"),
    ("paused", "Paused · 720p"),
]:
    case = root / key
    if key == "2160p24" and not case.is_dir():
        continue
    with (case / "frames.csv").open() as f:
        times = [float(row["submit_ms"]) for row in csv.DictReader(f)]
    data.append(dict(**analyze(case), title=title, frames=times))
photo = base64.b64encode((root / "720p24/theater.png").read_bytes()).decode()
# The controller trial is separate from the uninterrupted frame traces.
control = root / "controls" / "timings.csv"
section = ""
if control.exists() and "pace_mean_ms" not in data[0]:
    with control.open() as f:
        events = list(csv.DictReader(f))
    seeks = [r for r in events if r["action"] == "seek"]
    times_ms = [int(r["elapsed_us"]) / 1000 for r in seeks]
    err = max(abs(int(r["video_pts_us"]) - int(r["target_us"])) for r in seeks)
    bars = "".join(
        f'<div class="seek"><span>{i:02d}</span><span>{int(r["target_us"]) / 1e6:.2f} s</span>'
        f"<span>{'Paused' if r['paused'] == 'true' else 'Playing'}</span>"
        f'<i style="width:{100 * t / max(times_ms):.2f}%"></i><b>{t:.1f} ms</b></div>'
        for i, (r, t) in enumerate(zip(seeks, times_ms), 1)
    )
    section = f"""<section><h2>Seeking in the 1080p movie</h2>
    <p>The median wait was <b>{statistics.median(times_ms):.1f} ms</b> over {len(seeks)} seeks.
    The longest was <b>{max(times_ms):.1f} ms</b>. Every first frame was within
    {err / 1000:.3f} ms of its requested timestamp.</p>
    <small>Trial · Target time · Player state · Time to first submission</small>
    <div class="seeks">{bars}</div>
    <small>This separate test used the timeline and 10-second jumps with SRT captions.
    Timing starts when the app handles the request and ends when the first replacement
    frame returns from xrEndFrame. Input delivery, display latency and audio restart are excluded.</small></section>"""
version = (
    "0.3.0" if "LOAD index=" in (root / "720p24/session.txt").read_text() else "0.2.0"
)
comparison = ""
photos = ""
details = ""
history = {}
if "ahb_intervals" in data[0]:
    version = "0.4.0"
    old_root = Path(__file__).resolve().parents[1] / "benchmarks/pico-0.3.0"
    old_photo = base64.b64encode(
        (old_root / "720p24/theater.png").read_bytes()
    ).decode()
    photos = f"""
    <img hidden id="old" src="data:image/png;base64,{old_photo}" alt="Phase 3 auditorium in the emulator">
    <nav aria-label="Compare auditorium captures">
    <button onclick="switchRoom(false)" id="after" aria-pressed="true">Phase 4</button>
    <button onclick="switchRoom(true)" id="before" aria-pressed="false">Phase 3</button>
    </nav>"""
    details = f"""<p>All <b>{sum(d["ahb_intervals"] for d in data):,} intervals</b> used imported Android hardware buffers.
    The app held zero bytes of decoded video in its CPU frame buffers during these samples.
    Copies inside the driver or emulator are outside the measurement.</p>"""
    if any(d["scene"] == "2160p24" for d in data):
        details += "<p>The 4K test decoded 3840 × 2160 at 24 fps from an upscale of Orbit. Phase 3 supported input up to 1080p. Eye render targets stayed at 1920 × 1920.</p>"
    if "pace_mean_ms" in data[0]:
        version = "0.4.1"
        photos = photos.replace(">Phase 4<", ">Phase 4.1<")
        frames, seek_rows = compare(root)
        builds = ["0.3.0", "0.4.0", "0.4.1"]
        # Keep both original 60-second traces selectable at their native length.
        for r in frames:
            if r["version"] == version:
                continue
            path = ARCHIVE / ("pico-" + r["version"]) / r["scene"] / "frames.csv"
            r["frames"] = [float(x["submit_ms"]) for x in read_csv(path)]
            history.setdefault(r["scene"], {})[r["version"]] = r
        by_scene = {(r["scene"], r["version"]): r for r in frames}
        seek = {(r["scene"], r["version"]): r for r in seek_rows}

        def cell(rows, scene, key, field):
            entry = rows.get((scene, key))
            if not entry:
                return "<td>—</td>"
            value = entry[field]
            return (
                f"<td>{value:.3f}</td>"
                if isinstance(value, float)
                else f"<td>{value}</td>"
            )

        def compare_table(rows, scenes, metrics):
            content = ""
            for scene in scenes:
                for field, label in metrics:
                    cells = "".join(cell(rows, scene, v, field) for v in builds)
                    content += (
                        f"<tr><td>{TITLES[scene]}</td><td>{label}</td>{cells}</tr>"
                    )
            return f"""<div class="scroll"><table class="versions"><tr><th>Scene</th><th>Metric</th>
            <th>Phase 3</th><th>Phase 4</th><th>4.1</th></tr>{content}</table></div>"""

        pacing_table = compare_table(
            by_scene,
            CASES,
            [
                ("p99_ms", "P99 · ms"),
                ("peak_ms", "Peak · ms"),
                ("over25", "Over 25 ms"),
            ],
        )
        seek_table = compare_table(
            seek,
            ["1080p30", "2160p24"],
            [
                ("median_ms", "Median · ms"),
                ("peak_ms", "Longest · ms"),
                ("paused_median_ms", "Paused median · ms"),
                ("playing_median_ms", "Playing median · ms"),
                ("timestamp_error_ms", "Max timestamp error · ms"),
            ],
        )
        diagnostics = compare_table(
            by_scene,
            CASES,
            [
                ("wake_p99_ms", "Wake interval P99 · ms"),
                ("draw_p99_ms", "CPU draw P99 · ms"),
                ("mean_gpu_ms", "Stereo GPU mean · ms"),
                ("app_cpu_pct", "App CPU · %"),
                ("app_pss_mib", "App PSS · MiB"),
            ],
        )
        before, now = [seek["2160p24", v]["median_ms"] for v in builds[1:]]
        halves = "".join(
            f"""<tr><td>{TITLES[r["scene"]]}</td>
        <td>{r["first_3600_p99_ms"]:.3f}</td><td>{r["second_3600_p99_ms"]:.3f}</td>
        <td>{r["p99_ms"]:.3f}</td></tr>"""
            for r in frames
            if r["version"] == version
        )
        repeat_rows = repeats(root)
        repeat_note = ""
        if len(repeat_rows) > 1:
            medians = ", ".join(f"{r['median_ms']:.1f}" for r in repeat_rows)
            repeat_note = f"<p>Across {len(repeat_rows)} separate 4K launches, the medians were {medians} ms in order. The comparison uses the first launch, with 15 requests per release.</p>"
        retest = root / "recheck/results.csv"
        if retest.is_file():
            retests = read_csv(retest)
            rechecks = "".join(
                f"<tr><td>{r['version']}</td><td>{'4K' if r['test'] == 'controls-4k' else '1080p'}</td>"
                + "".join(
                    f"<td>{float(r[key]):.1f}</td>"
                    for key in ["median_ms", "playing_median_ms", "peak_ms"]
                )
                + "</tr>"
                for r in retests
            )
            repeat_note += f"""<h3>Same-session retest · ms</h3>
            <p>Both signed APKs were installed in turn and tested with both clips. The 4K median improved again, while the longest 4K seek rose above a second. The 1080p playing median was slower on 4.1 in both comparisons.</p>
            <div class="scroll"><table><tr><th>Release</th><th>Input</th><th>Median</th><th>Playing median</th><th>Longest</th></tr>{rechecks}</table></div>"""
        outliers = list(spikes(root))
        stall_rows = "".join(
            f"<tr><td>{TITLES[r['scene']]}</td><td>{r['interval']}</td>"
            + "".join(
                f"<td>{float(r[key]):.3f}</td>"
                for key in ["submit_ms", "wait_ms", "pace_ms", "draw_ms"]
            )
            + "</tr>"
            for r in outliers
        )
        stall_table = (
            f"""<section><h2>Intervals over 25 ms · 4.1</h2>
        <p>All {len(outliers)} long intervals remain in the results. The columns show elapsed milliseconds in xrWaitFrame, the pacing step and CPU drawing. Other work also contributes to the total.</p>
        <div class="scroll"><table><tr><th>Scene</th><th>Interval</th><th>Total</th><th>XR wait</th><th>Pacing</th><th>Draw</th></tr>{stall_rows}</table></div></section>"""
            if outliers
            else ""
        )
        comparison = f"""<section><h2>Phase 3, Phase 4 and 4.1</h2>
        <p>Each 4.1 trace spans two minutes. The archived releases ran for one minute each on the same emulator with matching media. Phase 3 supported up to 1080p.</p>
        {pacing_table}
        <h3>P99 by minute · ms</h3>
        <div class="scroll"><table class="versions"><tr><th>Scene</th><th>First 3,600</th><th>Last 3,600</th><th>All 7,200</th></tr>{halves}</table></div>
        <small>Each percentile uses the full set of intervals for that column. Camera angle differed slightly in Phase 3. One run per scene cannot establish repeatability.</small></section>
        {stall_table}
        <section><h2>Seeking to a scene</h2><p>Median 4K seek time went from <b>{before:.1f} ms</b> to <b>{now:.1f} ms</b> ({(now / before - 1) * 100:+.1f}%).</p>{seek_table}{repeat_note}
        <small>15 seeks per file and build, with 9 paused and 6 playing. Movie opens are excluded. The player times each request until the first replacement OpenXR submission. The targets vary slightly with controller timing.</small></section>
        <section><h2>Where the time went</h2>
        <p>Phase 4 showed more variation between returns from xrWaitFrame and longer CPU draw times. Version 4.1 reuses Vulkan commands and briefly delays early frames before sampling head pose. The delay is included in submission intervals.</p>
        {diagnostics}
        <small>Wake intervals are reconstructed from consecutive submission times and the recorded time after each wait. These percentiles cannot be added together. PSS measures the app process only.</small></section>"""
        section = ""
        for folder, label in [("controls-4k", "4K"), ("controls", "1080p")]:
            with (root / folder / "timings.csv").open() as f:
                jumps = [r for r in csv.DictReader(f) if r["action"] == "seek"]
            scale = max(int(r["elapsed_us"]) for r in jumps)
            bars = "".join(
                f'<div class="seek"><span>{i:02d}</span><span>{int(r["target_us"]) / 1e6:.2f} s</span>'
                f"<span>{'Paused' if r['paused'] == 'true' else 'Playing'}</span>"
                f'<i style="width:{100 * int(r["elapsed_us"]) / scale:.2f}%"></i><b>{int(r["elapsed_us"]) / 1000:.1f} ms</b></div>'
                for i, r in enumerate(jumps, 1)
            )
            section += f"""<section><h2>4.1 · {label} seek timings</h2>
            <small>Trial · Target · State · Time to first submission. Bar lengths are relative to the longest {label} seek.</small><div class="seeks">{bars}</div></section>"""
html = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>PicoCinema • PICO Emulator screening report</title>
<link rel="icon" href="data:,">
<style>
*{box-sizing:border-box}body{margin:0;background:#100f15;color:#f6f3ee;font:16px/1.55 system-ui,sans-serif;font-variant-numeric:tabular-nums}
main{max-width:1090px;padding:0 26px 48px;margin:auto}header,nav,.row{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}
header{padding:26px 0;color:#ecc68f;font:600 13px monospace;letter-spacing:2px;text-transform:uppercase}
header b{color:#fff6e0}img[hidden]{display:none}img{width:100%;border-radius:12px;display:block}
section{background:#1b1923;border:1px solid #322e38;padding:24px;border-radius:16px;margin-top:22px}
h1,h2{font-weight:540;letter-spacing:-.03em;line-height:1.14;margin:8px 0 14px}
h1{font-size:clamp(32px,5vw,56px);margin-top:32px}h2{font-size:25px}
p,small,li{color:#bebac9}small{display:block;margin-top:7px;font-size:14px}b{color:#f8cf91}
nav{justify-content:start;gap:7px}button{cursor:pointer;color:white;background:none;border:1px solid #5e5362;border-radius:8px;padding:10px 13px;font:500 14px system-ui}
button[aria-pressed=true]{background:#ffce8c;color:#2e1710;border-color:transparent}
.cards{display:grid;grid-template-columns:repeat(4,1fr);margin:26px 0 6px;gap:20px}.cards b{font-size:28px;font-weight:520;white-space:nowrap}
.scroll{overflow-x:auto}table{width:100%;border-collapse:collapse;text-align:right;font-size:15px;white-space:nowrap}td,th{padding:11px 12px;border-bottom:1px solid #39343f}
td:first-child,th:first-child{text-align:left;padding-left:0}th{font-weight:500;color:#f8cf91}
#versions[hidden]{display:none}#versions{margin-top:14px;border-top:1px solid #38323d;padding-top:12px}
#builds button{border:0;border-radius:0;border-bottom:2px solid transparent;color:#bbb6c7;padding:8px 11px}
#builds button[aria-pressed=true]{background:none;border-color:#ffcc8a;color:#ffcc8a}
#builds button:disabled{opacity:.45;cursor:default}
canvas{width:100%;height:240px;display:block;margin-top:14px}
#read{min-height:26px;color:#cdbda8;font:14px monospace}footer{margin-top:24px}
@media(max-width:680px){main{padding:0 12px 24px}section{padding:15px}.cards{grid-template-columns:1fr 1fr}button{font-size:12px;padding:8px}.cards b{font-size:22px}}
.seeks{margin:18px 0}.seek{display:grid;grid-template-columns:2em 5em 5em 1fr 6em;gap:6px;align-items:center;font-size:clamp(11px,2vw,15px);padding:5px 0}.seek i{background:#ffca89;height:8px;border-radius:4px}.seek b{text-align:right}.seek span:first-child{color:#a5a1b3}
@media(max-width:480px){.seek{grid-template-columns:1.6em 4.3em 4em 1fr 5.4em;gap:3px}header{font-size:10px}h1{font-size:30px}}
.versions td:last-child{color:#ffcf93;font-weight:600}.versions td:nth-child(2){text-align:left;color:#c8c4ce}
.versions tr:nth-child(even){background:#ffffff03}
</style>
<main>
<header><a style="color:inherit" href="https://coldrazer.github.io/PicoCinema/">PicoCinema</a><a style="color:inherit" href="https://coldrazer.github.io/PicoCinema/web-theater.html">Web Theater · 0.5.0 →</a><span>Local playback &nbsp; / &nbsp; @@VERSION@@</span></header>
<img id="new" src="data:image/png;base64,@@IMAGE@@" alt="A frame from Orbit playing in the red velvet theater on the PICO Emulator">
<div class="row" style="margin-top:12px"><small>PICO Emulator capture · Orbit · 1280 × 720 · 24 fps</small>@@PHOTOS@@</div>
<h1>PICO Emulator performance</h1>
<p>Rust · OpenXR · Vulkan · Android MediaCodec · AAudio<br>
Each new trial measures @@COUNT@@ consecutive stereo submissions after 180 warmup intervals. The 1080p file is an upscale of the same 24-second film, converted to 30 fps for decoder testing.</p>
@@DETAILS@@
<section><div class="row"><h2>Frame pacing</h2><nav id="choices" aria-label="Playback scenario"></nav></div>
<div id="versions" class="row" hidden><nav id="builds" aria-label="Release"></nav><small id="length"></small></div>
<div class="cards" id="cards"></div>
<canvas id="plot" tabindex="0" aria-label="Raw intervals between completed OpenXR submissions"></canvas>
<div id="read"></div>
<small>The horizontal axis counts submissions. The vertical axis shows milliseconds. The dashed guides mark 16.67 ms and the 25 ms spike threshold. Each dot above that threshold is one recorded interval.</small></section>
@@COMPARISON@@
@@CONTROL@@
<section><h2>Measured results · @@VERSION@@</h2><div class="scroll"><table id="stats"></table></div>
<p>Movie rate counts changes in the video frame serial across submissions, including loop transitions. Video serials skipped counts frames produced by the decoder that never appeared in a sampled submission. Repeated video frames are expected on a 60 Hz view.</p>
<small>GPU timings come from timestamps spanning both eyes on the previous use of each swapchain image. CPU is the app process alone with one virtual core equal to 100%. Memory is app PSS after capture. Launch is Android activity TotalTime.</small></section>
<section><h2>Measurement limits</h2>
<p>The app counts completed OpenXR submissions. The profiler did not supply application FPS. PICO CLI returned FAIL in its SPR check using a 90 fps fallback on this 60 Hz emulator. These measurements do not establish displayed FPS or headset performance.</p>
<p>Audio counters are reported by AAudio at completed loop boundaries. Presentation timestamps are used for playback scheduling. Physical speaker output and end-to-end lip sync require a headset test.</p>
<small>PICO Emulator · guest 6.3.2 · Android API 36 · ARM64 · 1920 × 1920 per eye</small></section>
<footer><small><a style="color:inherit" href="https://github.com/coldrazer/PicoCinema/tree/main/benchmarks">Raw measurements and test method</a> · <a style="color:inherit" href="https://coldrazer.github.io/PicoCinema/">Download PicoCinema</a></small></footer>
</main><script>
const historyData=@@HISTORY@@,trials=@@DATA@@,el=id=>document.getElementById(id),canvas=el("plot"),ctx=canvas.getContext("2d");
const metrics=[['submission_hz','XR submissions / s'],['video_changes_hz','Movie frame changes / s'],['skipped_serials','Video serials skipped'],['p50_ms','Median interval · ms'],['p95_ms','P95 interval · ms'],['p99_ms','P99 interval · ms'],['peak_ms','Peak interval · ms'],['over25','Intervals over 25 ms'],['mean_draw_ms','Mean CPU draw · ms'],['mean_gpu_ms','Mean stereo GPU · ms'],['app_cpu_pct','App CPU · %'],['app_pss_mib','App memory · MiB'],['startup_ms','Activity launch · ms'],['loops','Complete playthroughs logged'],['audio_frames_complete','PCM frames in complete loops'],['end_xruns','Audio xruns in complete loops'],['cli_verdict','PICO CLI verdict']];
function switchRoom(old){
 el('old').hidden=!old;el('new').hidden=old;
 el('before').setAttribute('aria-pressed',old);el('after').setAttribute('aria-pressed',!old);
}
if('ahb_intervals' in trials[0])metrics.push(['ahb_intervals','Imported intervals'],['max_host_video_bytes','Peak CPU video bytes per frame']);
if('recordings' in trials[0])metrics.push(['recordings','Command recordings'],['pace_mean_ms','Mean pacing delay · ms'],['pace_p99_ms','P99 pacing delay · ms'],['busy_p99_ms','P99 after pacing · ms']);
el('stats').innerHTML='<tr><th>Metric</th>'+trials.map(d=>'<th>'+d.title+'</th>').join('')+'</tr>'+metrics.map(([key,label])=>'<tr><td>'+label+'</td>'+trials.map(d=>'<td>'+d[key]+'</td>').join('')+'</tr>').join('');
let current=0,version="@@VERSION@@",active=trials[0];
const older=Object.keys(historyData).length>0;
if(older){
 el("versions").hidden=false;
 for(const [key,label] of [["0.3.0","Phase 3"],["0.4.0","Phase 4"],["0.4.1","4.1"]]){
  const button=document.createElement("button");
  button.dataset.key=key;button.textContent=label;
  button.onclick=()=>{version=key;show(current)};
  el("builds").append(button);
 }
}
const allRuns=[...trials,...Object.values(historyData).flatMap(x=>Object.values(x))];
const cap=Math.max(32,Math.ceil(Math.max(...allRuns.map(r=>r.peak_ms))/5)*5);
let cursor=-1;
function plot(mark=-1){
 cursor=mark;
 const a=active.frames,w=canvas.clientWidth,h=canvas.clientHeight,dpr=window.devicePixelRatio||1;
 canvas.width=w*dpr;canvas.height=h*dpr;ctx.scale(dpr,dpr);
 const x=i=>43+(w-64)*i/(a.length-1),y=t=>h-29-(h-46)*t/cap;
 ctx.font='12px system-ui';ctx.fillStyle='#c0b5ba';ctx.textAlign='right';
 for(let tick of [0,10,16.67,25,cap]){
  ctx.setLineDash(tick===25||tick===16.67?[5,4]:[]);ctx.strokeStyle=tick===25?'#c87465':'#534b59';
  ctx.beginPath();ctx.moveTo(43,y(tick));ctx.lineTo(w-20,y(tick));ctx.stroke();ctx.fillText(tick,37,y(tick)+4);
 }
 ctx.setLineDash([]);ctx.textAlign='center';for(let i of [0,1,2,3,4].map(n=>Math.max(0,n*a.length/4-1)))ctx.fillText(i+1,x(i),h-6);
 ctx.strokeStyle='#ffcb88';ctx.beginPath();a.forEach((v,i)=>ctx.lineTo(x(i),y(v)));ctx.stroke();
 a.forEach((v,i)=>{if(v>25||i===mark){ctx.fillStyle=i===mark?'white':'#ff867e';ctx.beginPath();ctx.arc(x(i),y(v),4,0,7);ctx.fill()}});
 el('read').textContent=mark<0?'Hover or focus the chart and use the arrow keys to inspect an interval.':'Interval '+(mark+1)+' · '+a[mark].toFixed(3)+' ms';
}
function show(i){
 current=i;
 const choices=historyData[trials[i].scene]||{};
 if(!choices[version])version="@@VERSION@@";
 const d=active=choices[version]||trials[i];
 if(older){
  for(const button of el("builds").children){
   const key=button.dataset.key;
   button.disabled=key!=="@@VERSION@@"&&!choices[key];
   button.setAttribute("aria-pressed",key===version);
  }
  el("length").textContent=d.frames.length.toLocaleString("en-US")+" intervals · "+Math.round(d.seconds)+" s";
 }
 Array.from(el('choices').children).forEach((b,j)=>b.setAttribute('aria-pressed',i===j));
 el('cards').innerHTML=[['XR submissions / s',d.submission_hz.toFixed(2)],['P99 interval',d.p99_ms.toFixed(2)+' ms'],['Over 25 ms',d.over25],['App PSS',d.app_pss_mib.toFixed(1)+' MiB']].map(([k,v])=>'<div><small>'+k+'</small><b>'+v+'</b></div>').join('');plot();
}
trials.forEach((d,i)=>{let b=document.createElement('button');b.textContent=d.title;b.onclick=()=>show(i);el('choices').append(b)});
canvas.onpointermove=e=>plot(Math.round(Math.max(0,Math.min(1,(e.offsetX-43)/(canvas.clientWidth-64)))*(active.frames.length-1)));
canvas.onkeydown=e=>{
 if(!["ArrowRight","ArrowLeft","Home","End"].includes(e.key))return;
 e.preventDefault();
 const max=active.frames.length-1;
 const position=e.key==="Home"?0:e.key==="End"?max:cursor+(e.key==="ArrowRight"?1:-1);
 plot(Math.min(max,Math.max(0,position)));
};
canvas.onpointerleave=()=>plot();window.onresize=()=>plot();show(0);
</script></html>"""
Path(sys.argv[2]).write_text(
    html.replace("@@IMAGE@@", photo)
    .replace("@@VERSION@@", version)
    .replace("@@COUNT@@", f"{len(data[0]['frames']):,}")
    .replace("@@CONTROL@@", section)
    .replace("@@COMPARISON@@", comparison)
    .replace("@@PHOTOS@@", photos)
    .replace("@@DETAILS@@", details)
    .replace("@@HISTORY@@", json.dumps(history, separators=(",", ":")))
    .replace("@@DATA@@", json.dumps(data, separators=(",", ":")))
)
