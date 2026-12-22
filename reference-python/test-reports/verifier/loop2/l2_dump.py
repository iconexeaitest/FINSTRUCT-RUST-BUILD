import openpyxl, sys, pathlib
V=pathlib.Path(__file__).resolve().parent
vals=openpyxl.load_workbook(V/"recalc_linked.xlsx",data_only=True)
form=openpyxl.load_workbook(V.parents[1]/"outputs/ITFL_FY26_FS_linked.xlsx")
print(vals.sheetnames)
print("names:",[n for n in form.defined_names][:200])
for s in sys.argv[1:]:
    ws=vals[s]; wf=form[s]
    print("=====",s, ws.dimensions, "print_area",wf.print_area, "fitH",wf.page_setup.fitToHeight, wf.sheet_properties.pageSetUpPr)
    for r in range(1,ws.max_row+1):
        row=[ws.cell(r,c).value for c in range(1,min(ws.max_column,9)+1)]
        if any(v is not None for v in row):
            print(r,[round(v,4) if isinstance(v,float) else v for v in row])
