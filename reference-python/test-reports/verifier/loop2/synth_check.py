import csv, re, pathlib, sys
R=pathlib.Path(__file__).resolve().parents[3]
S=R/"live-test/synthetic"
for t in ["DIV1","DIV2","LLP","PART","PROP","AOP","NPO"]:
    m={r["Code"]:r for r in csv.DictReader(open(R/f"app/templates/Master-codes-{t}.csv",encoding="utf-8-sig"))}
    rows=list(csv.DictReader(open(S/t/"TB.csv",encoding="utf-8")))
    miss=[r["Ref code"] for r in rows if r["Ref code"] not in m]
    cy=sum(int(r["Final Closing CY"]) for r in rows); py=sum(int(r["Prev Year Figure"]) for r in rows)
    def agg(col):
        a=eq=ol=pl=inc=oth=tax=dep=oci=0
        for r in rows:
            v=int(r[col]); mm=m.get(r["Ref code"]); 
            if not mm: continue
            st,g,h=mm["Statement"],mm["Group"],mm["Heading"]
            if st=="BS":
                gl=g.lower()
                if "asset" in gl or g=="Investments" or h.lower().startswith(("non-current assets","current assets","assets","application")): a+=v
                elif v!=0 and ("fund" in gl or "capital" in gl or "equity" in gl or "reserve" in gl or "members" in gl): eq+=v
                else: ol+=v
            elif st=="OCI": oci+=v
            else:
                pl+=v
                if "tax" in g.lower() and "expense" in g.lower(): tax+=v
                if v<0: inc+=-v
                if "depreciation" in (r["Name as per Books"]+h+g).lower(): dep+=v
        return dict(assets=a,eq_ledgers=-eq,oth_liab=-ol,net_result=-pl,tax=tax,credits_in_PL=inc,dep=dep,oci=-oci)
    c,p=agg("Final Closing CY"),agg("Prev Year Figure")
    lab=sum('SYNTHETIC' in r["Name as per Books"] for r in rows)
    print(f"== {t}: ledgers {len(rows)} missing-codes {miss} sumCY {cy} sumPY {py}")
    for k in c: print(f"   {k:14s} CY {c[k]:>14,} PY {p[k]:>14,}")
    print("   assets-(eq+ol+result)  CY", c['assets']-(c['eq_ledgers']+c['oth_liab']+c['net_result']+c['oci']), "PY", p['assets']-(p['eq_ledgers']+p['oth_liab']+p['net_result']+p['oci']))
