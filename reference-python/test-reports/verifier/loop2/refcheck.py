import re, pathlib, random
R=pathlib.Path(__file__).resolve().parents[3]
S=R/"live-test/indian-terrain-fy26/source"
src={k:(S/f).read_text(encoding="utf-8",errors="ignore").split("\n") for k,f in [("AR","ITFL_17th_Annual_Report.txt"),("Notice","ITFL_17th_AGM_Notice.txt")]}
def pagemap(lines):
    pm=[];p=0
    for l in lines:
        m=re.match(r"=+ PAGE (\d+) =+",l.strip())
        if m:p=int(m.group(1))
        pm.append(p)
    return pm
pm={k:pagemap(v) for k,v in src.items()}
rows=[l for l in (R/"test-reports/outputs/reports_check.md").read_text(encoding="utf-8").split("\n") if l.startswith("| `")]
out=[];bad=[]
for l in rows:
    c=[x.strip() for x in l.strip("|").split("|")]
    fact,val,fil,page,line,status=c[:6]
    doc="Notice" if "Notice" in fil else "AR"
    m=re.search(r"L(\d+)",line)
    if not m: continue
    ln=int(m.group(1)); pages=[int(x) for x in re.findall(r"p\.(\d+)",page)]
    rngs=re.findall(r"p\.(\d+)-(\d+)",page)
    allowed=set(pages)
    for a,b in rngs: allowed|=set(range(int(a),int(b)+1))
    actual=pm[doc][ln-1] if ln<=len(pm[doc]) else None
    # first cited page in the line field
    mp=re.search(r"p\.(\d+) L(\d+)",line)
    lp=int(mp.group(1)) if mp else None
    ok_page = actual in allowed or actual==lp
    txt=" ".join(src[doc][max(0,ln-3):ln+2]).lower()
    v=val.strip("`").lower()
    toks=[t for t in re.findall(r"[a-z0-9]+",v) if len(t)>=3][:4]
    hit=sum(t in txt for t in toks)
    out.append((fact,val[:40],doc,page,ln,actual,ok_page,f"{hit}/{len(toks)}"))
    if not ok_page: bad.append(out[-1])
print("rows with line refs:",len(out)); print("page mismatches:",len(bad))
for b in bad: print("  BAD",b)
random.seed(7)
for o in random.sample(out,26): print(o)
