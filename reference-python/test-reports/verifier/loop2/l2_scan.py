import openpyxl, re, pathlib
V=pathlib.Path(__file__).resolve().parent
O=V.parents[1]/"outputs"
form=openpyxl.load_workbook(O/"ITFL_FY26_FS_linked.xlsx")
vals=openpyxl.load_workbook(V/"recalc_linked.xlsx",data_only=True)
ST=[s for s in form.sheetnames if s in("BS","PL","SOCE","CFS") or s.startswith("Note_")]
errs=[];consts=[]
for s in form.sheetnames:
    for row in vals[s].iter_rows():
        for c in row:
            if isinstance(c.value,str) and re.match(r"#(REF!|VALUE!|DIV/0!|NAME\?|N/A|NUM!|NULL!)",c.value): errs.append(f"{s}!{c.coordinate}")
for s in ST:
    ws=form[s]
    for row in ws.iter_rows():
        for c in row:
            if isinstance(c.value,(int,float)) and not isinstance(c.value,bool) and c.column>1:
                consts.append(f"{s}!{c.coordinate}={c.value}")
print("errors",errs or "none")
print("consts",len(consts)); 
import collections
print(collections.Counter(x.split('!')[1][0] for x in consts))
print([x for x in consts if not x.split('!')[1].startswith('B')][:40])
# note sheets: hidden rows, header/footer, hidden col D, zero rows visible
nz=0; tot=0; hdr=0
for s in form.sheetnames:
    if not s.startswith("Note_") or s.startswith("Note_1_2"): continue
    ws=form[s]; wv=vals[s]
    hf=(ws.oddHeader.center.text or "")+(ws.oddHeader.left.text or "")+(ws.oddFooter.center.text or "")+(ws.oddFooter.left.text or "")+(ws.oddFooter.right.text or "")
    if hf: hdr+=1
    for r in range(3,ws.max_row):
        b,c_=wv.cell(r,2).value,wv.cell(r,3).value
        if b in (0,None) and c_ in (0,None) and wv.cell(r,1).value:
            tot+=1
            if not ws.row_dimensions[r].hidden: nz+=1
print("note sheets with header/footer:",hdr,"; nil rows:",tot,"visible nil rows:",nz)
ws=form["Note_3_Property_Plant_and_Equ"]; print("Note3 hdr/ftr:",ws.oddHeader.center.text,ws.oddHeader.left.text,"|",ws.oddFooter.left.text,ws.oddFooter.center.text,ws.oddFooter.right.text,"| colD hidden",ws.column_dimensions['D'].hidden, [ (r,ws.row_dimensions[r].hidden) for r in (3,4,10,12,13)])
for s in ("BS","PL","SOCE","CFS"):
    ws=form[s]; print(s,"widths",{k:v.width for k,v in ws.column_dimensions.items()},"fitW",ws.page_setup.fitToWidth,"fitH",ws.page_setup.fitToHeight,"orient",ws.page_setup.orientation)
for s in ("Mapped_TB","SchIII_Master","Adjustments","Company_Info"):
    ws=form[s]; print(s,"print_area",ws.print_area,"state",ws.sheet_state)
# formulas sample
f=form["BS"]; print("BS C45",f["C45"].value,"| C66",f["C66"].value,"| A76",f["A76"].value,"| C71",f["C71"].value)
print("SOCE B17",form["SOCE"]["B17"].value,"E17",form["SOCE"]["E17"].value,"B22",form["SOCE"]["B22"].value, "B27",form["SOCE"]["B27"].value)
print("CFS D36",form["CFS"]["D36"].value,"C41",form["CFS"]["C41"].value,"C36",form["CFS"]["C36"].value)
print("PL A42",form["PL"]["A42"].value)
print("SOCE B27 font color", form["SOCE"]["B27"].font.color.rgb if form["SOCE"]["B27"].font.color else None, "numfmt",form["SOCE"]["B27"].number_format)
