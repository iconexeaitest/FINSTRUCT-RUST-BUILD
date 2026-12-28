#!/usr/bin/env python3
"""Makes the ten trial balances of version 4 and their answer keys. Every name and figure is invented.

    python3 tests/files/v4/make.py

Each case is a list of ledgers. A line is: kind | name | head | last year | this year | marks, in thousands of rupees.
Kinds: A asset, L fund or liability, I income, X expense, T tax, O other comprehensive income, P share of profit handed
to the partners. An amount stands on the natural side of its kind, so accumulated depreciation is a negative asset.
Marks: c cash and cash equivalents; m a movement of the year, which opens at nil; r a round amount; to=NAME the balance
into which a movement closes; open=N a balance that takes the result of the year, N parts of the whole; was=N the balance of the year before last; bank the ledger
that makes the books tally; dep=NAME accumulated depreciation that grows by that expense; first=NAME opening stock,
which is last year's closing stock of that asset; last=NAME closing stock; tax=NAMES a deferred tax that grows by these charges; n=NOTE a note whose total is in the key.
The balances of the year before last (`earlier`) stand only in the key. Last year's openings, movements and cash flow
come from them, so nothing in the walk is assumed twice.
The key is added up here from this list alone. Nothing in it comes from the program.
"""
import datetime
import json
import re
import zipfile
import zlib
from pathlib import Path

from openpyxl import Workbook
from openpyxl.styles import Alignment, Font, PatternFill

HERE = Path(__file__).parent
COLUMNS = ["REF CODE", "BS / PL", "Sch III GROUP", "SUB-GROUP", "HEADING", "Sub-Heading (MAPPING)", "Name as per Books (TB)",
           "Opening Balance", "Debit Transactions", "Credit Transactions", "Closing Bal (Book)", "Adj Debit", "Adj Credit",
           "FINAL CLOSING (CY)", "Prev Year Figure", "CFS classification"]

CASES = {}


def case(key, name, entity, division, unit, entry, rows, **more):
    CASES[key] = dict(name=name, entity=entity, division=division, unit=unit, entry=entry, rows=rows, **more)


case("company_as", "Tungabhadra Agro Foods Private Limited", "COMPANY", "I", "lakh",
     ("Depreciation on the cold room put to use in January, not charged in the books", 384500,
      "Depreciation on plant and machinery", "Accumulated depreciation"), """
L|Equity share capital - 45,00,000 shares of Rs 10|CO_EL001|45000|45000|r
L|Securities premium account|CO_EL005|18000|18000|r
L|General reserve|CO_EL006|12500|12500|r
L|Profit and loss account - balance brought forward|CO_EL007|96400|0|open=1
L|Term loan - Krishna Valley Bank (cold storage)|CO_EL010|78000|64000|r
L|Term loan - Agri Infra Finance Ltd|CO_EL011|9000|6000|r
L|Current maturities of term loan - Agri Infra Finance Ltd|CO_EL022|3000|3000|r
L|Unsecured loan from director - Mr Basavaraj Patil|CO_EL014|6500|6500|r
L|Deferred tax liability|CO_EL016|7420|0|tax=Deferred tax
L|Provision for gratuity - long term|CO_EL018|5830|6740|
L|Cash credit - Krishna Valley Bank|CO_EL020|42600|51800|
L|Current maturities of term loan - Krishna Valley Bank|CO_EL022|14000|14000|r
L|Sundry creditors - micro and small enterprises|CO_EL025|18650|22340|n=Trade payables
L|Sundry creditors - growers and mandis|CO_EL026|61240|68910|n=Trade payables
L|Sundry creditors - packing and others|CO_EL026|14380|17120|n=Trade payables
L|Advances received from customers|CO_EL027|3260|4870|
L|GST payable|CO_EL028|2140|2980|
L|TDS payable|CO_EL028|640|790|
L|PF and ESI payable|CO_EL028|410|465|
L|Salaries and wages payable|CO_EL029|4270|4960|
L|Interest accrued but not due on term loans|CO_EL110|690|580|
L|Expenses payable|CO_EL031|3180|3640|
L|Provision for income tax (net of advance tax)|CO_EL032|1700|1600|
A|Factory land - freehold|CO_AS001|26500|26500|r n=Property, plant and equipment
A|Factory building and godown|CO_AS003|68400|71900|n=Property, plant and equipment
A|Plant and machinery - pulping and freezing lines|CO_AS004|142600|163800|n=Property, plant and equipment
A|Furniture and fixtures|CO_AS005|4120|4380|n=Property, plant and equipment
A|Motor vehicles - refrigerated vans|CO_AS006|15800|18900|n=Property, plant and equipment
A|Computers and printers|CO_AS008|3150|3620|n=Property, plant and equipment
A|Accumulated depreciation|CO_AS046|-81400|0|dep=Depreciation on plant and machinery n=Property, plant and equipment
A|Capital work-in-progress - second cold room|CO_AS015|6200|9400|
A|Capital advances to machinery suppliers|CO_AS023|1800|2600|
A|Electricity and other security deposits|CO_AS022|3900|4100|
A|Stock of raw materials - fruit and pulp|CO_AS028|38400|44700|n=Inventories
A|Stock of finished goods|CO_AS030|46900|52300|n=Inventories
A|Stock of packing materials and stores|CO_AS032|7200|8100|n=Inventories
A|Sundry debtors - less than six months|CO_AS033|118400|131600|n=Trade receivables
A|Sundry debtors - more than six months|CO_AS034|5400|6100|n=Trade receivables
A|Cash in hand|CO_AS035|285|310|c
A|Krishna Valley Bank - current account|CO_AS036|0|0|c bank
A|Fixed deposits with bank - margin for bank guarantee|CO_AS109|4500|5000|r
A|Advances to suppliers|CO_AS038|6900|7700|
A|Prepaid expenses|CO_AS039|1450|1680|
A|GST input tax credit|CO_AS042|5300|6150|
A|Interest accrued on fixed deposits|CO_AS043|180|210|
I|Sales - frozen fruit and pulp (domestic)|CO_PL001|836000|941000|n=Revenue from operations
I|Sales - export of pulp|CO_PL001|262000|318000|n=Revenue from operations
I|Export incentives|CO_PL004|5200|6300|n=Revenue from operations
I|Interest on fixed deposits|CO_PL005|310|345|
I|Exchange gain on export receipts|CO_PL102|1450|1890|
X|Opening stock of raw materials|CO_PL103|34200|0|first=Stock of raw materials - fruit and pulp
X|Purchase of fruit and raw materials|CO_PL104|684000|786500|
X|Closing stock of raw materials|CO_PL105|0|0|last=Stock of raw materials - fruit and pulp
X|Packing materials consumed|CO_PL013|58200|66900|
X|Opening stock of finished goods|CO_PL015|41800|0|first=Stock of finished goods
X|Closing stock of finished goods|CO_PL018|0|0|last=Stock of finished goods
X|Salaries and wages|CO_PL021|71300|79800|
X|Bonus to staff|CO_PL022|4200|4700|
X|Contribution to PF and ESI|CO_PL023|6100|6800|
X|Gratuity|CO_PL024|980|1120|
X|Staff welfare expenses|CO_PL026|2300|2550|
X|Directors remuneration|CO_PL027|9600|10800|r
X|Interest on term loans|CO_PL028|9900|8600|
X|Interest on cash credit|CO_PL029|3900|4700|
X|Bank charges|CO_PL031|840|910|
X|Depreciation on plant and machinery|CO_PL033|14800|16900|
X|Power and fuel - cold storage|CO_PL035|46200|51400|
X|Repairs to machinery|CO_PL036|7300|8100|
X|Repairs to building|CO_PL037|1900|2150|
X|Insurance|CO_PL041|2100|2380|
X|Rates and taxes|CO_PL040|860|940|
X|Freight outward|CO_PL049|38400|44100|
X|Travelling and conveyance|CO_PL044|3200|3650|
X|Legal and professional fees|CO_PL045|1900|2300|
X|Statutory audit fees|CO_PL046|600|650|r
X|Sales commission|CO_PL048|3700|4050|
X|CSR expenditure - school at Tungabhadra|CO_PL055|1900|2350|r
X|Miscellaneous expenses|CO_PL057|2400|2700|
T|Current income tax|CO_PL058|35900|40400|
T|Deferred tax|CO_PL059|620|740|
""", nature="makes and sells frozen fruit and pulp")

case("company_indas", "Sahyadri Rail Components Limited", "COMPANY", "II", "lakh",
     ("Warranty claims received after the year end for sales of the year", 1875000,
      "Warranty claims", "Provision for warranty"), """
A|Freehold land at Chakan|IA_AS001|142000|142000|r n=Property, plant and equipment
A|Factory buildings|IA_AS002|386000|412000|was=342000 n=Property, plant and equipment
A|Plant and equipment - forging and machining|IA_AS003|1184000|1326000|was=968000 n=Property, plant and equipment
A|Furniture and fixtures|IA_AS004|18600|20100|n=Property, plant and equipment
A|Vehicles|IA_AS005|21400|24800|n=Property, plant and equipment
A|Computers and servers|IA_AS007|26900|31200|n=Property, plant and equipment
A|Accumulated depreciation on PPE|IA_AS008|-612000|0|dep=Depreciation on property, plant and equipment n=Property, plant and equipment
A|Right-of-use asset - Pune office|IA_AS009|64000|64000|r
A|Accumulated depreciation on right-of-use asset|IA_AS010|-21400|0|dep=Depreciation on right-of-use assets
A|Capital work-in-progress - heat treatment line|IA_AS011|38000|21500|
A|Computer software|IA_AS015|14200|16900|
A|Accumulated amortisation of software|IA_AS018|-8300|0|dep=Amortisation of software
A|Security deposits given|IA_AS028|9200|9900|
A|Capital advances|IA_AS031|14800|11200|
A|Advance income tax (net of provisions)|IA_AS032|12600|15300|
A|Raw materials - steel billets and forgings|IA_AS035|298000|341000|was=262000 n=Inventories
A|Work-in-progress|IA_AS036|186000|204000|n=Inventories
A|Finished goods|IA_AS037|142000|157000|n=Inventories
A|Stores and spares|IA_AS039|36500|39800|n=Inventories
A|Investment in liquid mutual funds (FVTPL)|IA_AS040|85000|112000|
A|Trade receivables - railways and wagon builders|IA_AS042|748000|836000|was=622000 n=Trade receivables
A|Trade receivables - credit impaired|IA_AS044|14200|15600|n=Trade receivables
A|Allowance for expected credit loss|IA_AS045|-19800|0|dep=Allowance for expected credit loss (charge) n=Trade receivables
A|Cash on hand|IA_AS046|420|390|c
A|Deccan Mercantile Bank - current account|IA_AS047|0|0|c bank
A|Bank deposits up to three months|IA_AS048|60000|75000|r c
A|Margin money deposits|IA_AS052|22000|24500|
A|Interest accrued on bank deposits|IA_AS055|1900|2250|
A|Advances to suppliers|IA_AS059|41500|46800|
A|Prepaid expenses|IA_AS060|8600|9700|
A|GST input tax credit|IA_AS061|52300|58900|
L|Equity share capital - 2,50,00,000 shares of Rs 10|IA_EL001|250000|250000|r
L|Securities premium|IA_EL002|180000|180000|r
L|General reserve|IA_EL003|95000|95000|r
L|Retained earnings|IA_EL006|718000|0|open=1
L|Term loan - Deccan Mercantile Bank|IA_EL017|312000|268000|r was=356000
L|Lease liability - non-current|IA_EL022|32600|22100|
L|Provision for gratuity and leave - non-current|IA_EL027|58400|66200|
L|Deferred tax liabilities (net)|IA_EL029|74600|0|tax=Deferred tax+Tax on remeasurement of gratuity
L|Working capital loan - Deccan Mercantile Bank|IA_EL032|186000|214000|was=198000
L|Current maturities of term loan|IA_EL033|44000|44000|r
L|Lease liability - current|IA_EL036|9600|10500|
L|Trade payables - micro and small enterprises|IA_EL037|82400|94700|n=Trade payables
L|Trade payables - others|IA_EL038|386000|421000|n=Trade payables
L|Interest accrued on borrowings|IA_EL039|2900|2600|
L|Creditors for capital goods|IA_EL041|18700|14300|
L|Salaries and bonus payable|IA_EL042|46200|51900|
L|GST, TDS and PF payable|IA_EL045|28400|32600|
L|Advances from customers|IA_EL046|36800|29400|
L|Provision for gratuity and leave - current|IA_EL048|9800|11200|
L|Provision for warranty|IA_EL049|14500|17200|
I|Sale of products - couplers and draft gear|IA_PL001|2960000|3390000|n=Revenue from operations
I|Sale of products - wheel sets|IA_PL001|684000|742000|n=Revenue from operations
I|Machining services|IA_PL002|46000|52000|n=Revenue from operations
I|Sale of scrap|IA_PL003|38600|41900|n=Revenue from operations
I|Interest income on bank deposits|IA_PL004|6200|7400|
I|Fair value gain on mutual funds|IA_PL006|5100|6800|
I|Profit on sale of old machinery|IA_PL007|900|1300|
X|Cost of materials consumed|IA_PL010|2216000|2508000|
X|Opening stock of work-in-progress and finished goods|IA_PL012|301000|0|first=Work-in-progress+Finished goods
X|Closing stock of work-in-progress and finished goods|IA_PL013|0|0|last=Work-in-progress+Finished goods
X|Salaries, wages and bonus|IA_PL014|384000|430800|
X|Managerial remuneration|IA_PL014|14000|15200|r
X|Contribution to provident and other funds|IA_PL015|31200|35400|
X|Gratuity expense|IA_PL016|9600|10800|
X|Staff welfare|IA_PL018|14300|16100|
X|Interest on borrowings|IA_PL019|48200|45600|
X|Interest on lease liabilities|IA_PL020|4100|3300|
X|Bank charges and guarantee commission|IA_PL021|6700|7200|
X|Depreciation on property, plant and equipment|IA_PL023|96000|108000|
X|Depreciation on right-of-use assets|IA_PL024|10700|10700|r
X|Amortisation of software|IA_PL026|2700|3100|
X|Allowance for expected credit loss (charge)|IA_PL036|3200|3900|
X|Power and fuel|IA_PL027|162000|184000|
X|Repairs and maintenance|IA_PL029|58400|63900|
X|Insurance|IA_PL030|8200|9100|
X|Rates and taxes|IA_PL031|4600|5200|
X|Travelling and conveyance|IA_PL032|11800|13200|
X|Legal and professional fees|IA_PL033|14600|16800|
X|Payment to auditors|IA_PL034|2400|2600|r
X|CSR expenditure|IA_PL035|5600|6200|r
X|Freight outward and packing|IA_PL040|38200|41600|
X|Security, housekeeping and canteen|IA_PL040|21400|23100|
X|Testing and inspection charges|IA_PL040|16800|17900|
X|Warranty claims|IA_PL040|9400|10200|
X|Miscellaneous expenses|IA_PL040|11000|11400|
T|Current tax|IA_PL042|138000|163000|
T|Deferred tax|IA_PL043|6100|7900|
O|Remeasurement loss on gratuity|IA_OC001|-2100|-2400|
O|Tax on remeasurement of gratuity|IA_OC005|530|600|
""", nature="makes couplers, draft gear and wheel sets for railway wagons", public=True,
     sold=dict(asset="Plant and equipment - forging and machining", worn="Accumulated depreciation on PPE", gain="Profit on sale of old machinery", cy=(18000, 16400), py=(12000, 10900)))

case("section8", "Jeevanpath Skill Foundation", "SECTION8", "I", "lakh",
     ("Audit fee and stipend of March not provided for", 236000, "Trainer honorarium and stipend", "Expenses payable"), """
L|Equity share capital - 1,00,000 shares of Rs 10|CO_EL001|1000|1000|r
L|Income and expenditure account - balance brought forward|CO_EL007|21400|0|open=1
L|CSR grant received in advance - training centre|CO_EL111|6200|4100|
L|Unsecured loan from director - Ms Leela Kurup|CO_EL014|1500|1500|r
L|Provision for gratuity|CO_EL018|1180|1420|
L|Sundry creditors - micro and small enterprises|CO_EL025|390|460|n=Trade payables
L|Sundry creditors - training material and others|CO_EL026|1750|2060|n=Trade payables
L|TDS payable|CO_EL028|185|214|
L|PF and ESI payable|CO_EL028|142|163|
L|Salaries payable|CO_EL029|1120|1290|
L|Expenses payable|CO_EL031|640|710|
A|Workshop building at Thrissur|CO_AS003|9800|9800|r n=Property, plant and equipment
A|Training equipment - welding and electrical|CO_AS004|8600|10400|n=Property, plant and equipment
A|Furniture and fixtures|CO_AS005|2100|2300|n=Property, plant and equipment
A|Computers|CO_AS008|1900|2350|n=Property, plant and equipment
A|Accumulated depreciation|CO_AS046|-7400|0|dep=Depreciation n=Property, plant and equipment
A|Rent and electricity deposits|CO_AS022|760|760|r
A|Fees receivable from trainees|CO_AS033|1340|1580|n=Trade receivables
A|Cash in hand|CO_AS035|46|52|c
A|Malabar Union Bank - current account|CO_AS036|0|0|c bank
A|Malabar Union Bank - savings account|CO_AS053|3900|4600|c
A|Fixed deposits with bank - six months|CO_AS037|5000|6000|r
A|Advances to training partners|CO_AS038|820|940|
A|Prepaid insurance|CO_AS039|130|145|
A|TDS receivable|CO_AS040|410|480|
A|CSR grant receivable|CO_AS044|2400|3100|
I|CSR grants - skill training|CO_PL101|26800|31200|n=Revenue from operations
I|Government grant - skill mission|CO_PL101|11400|12900|n=Revenue from operations
I|General donations|CO_PL101|3600|4100|n=Revenue from operations
I|Course fees from trainees|CO_PL002|8200|9400|n=Revenue from operations
I|Interest on savings and fixed deposits|CO_PL005|480|560|
X|Salaries to teaching and centre staff|CO_PL021|19800|22700|
X|Contribution to PF and ESI|CO_PL023|1710|1960|
X|Gratuity|CO_PL024|210|240|
X|Staff welfare|CO_PL026|360|420|
X|Bank charges|CO_PL031|34|39|
X|Depreciation|CO_PL033|1650|1840|
X|Trainer honorarium and stipend|CO_PL057|11200|13100|
X|Training material and tools|CO_PL118|5900|6800|
X|Electricity charges|CO_PL035|1240|1410|
X|Rent of training centres|CO_PL039|2900|3100|
X|Repairs to equipment|CO_PL036|640|720|
X|Travelling expenses|CO_PL044|890|980|
X|Printing and stationery|CO_PL042|410|460|
X|Telephone and internet|CO_PL043|260|290|
X|Professional fees|CO_PL045|380|430|
X|Audit fees|CO_PL046|120|130|r
X|Insurance|CO_PL041|170|190|
""", nature="trains young people in trades such as welding and electrical work, and applies all its income to that object")

case("llp", "Indiranagar Design Studio LLP", "LLP", "", "thousand",
     ("Depreciation on computers bought in March, not charged in the books", 84750, "Depreciation", "Accumulated depreciation"), """
L|Partners contribution - Ms Ananya Hegde|LL_EL001|3000|3000|r
L|Partners contribution - Mr Farhan Qureshi|LL_EL001|3000|3000|r
L|Partners contribution - Ms Tara D'Souza|LL_EL001|1500|1500|r
L|Current account - Ms Ananya Hegde|LL_EL002|2140|2860|
L|Current account - Mr Farhan Qureshi|LL_EL002|1870|2310|
L|Current account - Ms Tara D'Souza|LL_EL002|940|1280|
L|Undistributed profit - balance brought forward|LL_EL006|5600|0|open=1
L|Vehicle loan - Cauvery Bank|LL_EL007|1400|900|r
L|Provision for gratuity|LL_EL016|820|990|
L|Current maturities of vehicle loan|LL_EL021|500|500|r
L|Sundry creditors - micro and small enterprises|LL_EL023|640|720|n=Trade payables
L|Sundry creditors - print and model makers|LL_EL024|2380|2710|n=Trade payables
L|Advances from clients|LL_EL105|1850|2240|
L|GST payable|LL_EL027|980|1120|
L|TDS payable|LL_EL028|310|365|
L|Salaries payable|LL_EL108|1430|1610|
A|Advance tax and TDS (net of provision for income tax)|LL_AS041|450|430|
A|Interior fit-out and furniture|LL_AS005|4300|4700|n=Property, plant and equipment
A|Computers and plotters|LL_AS007|6200|7600|n=Property, plant and equipment
A|Office equipment|LL_AS004|1450|1620|n=Property, plant and equipment
A|Car|LL_AS006|2600|2600|r n=Property, plant and equipment
A|Accumulated depreciation|LL_AS102|-5900|0|dep=Depreciation n=Property, plant and equipment
A|Design software licences|LL_AS011|1900|2300|
A|Accumulated amortisation of software|LL_AS104|-900|0|dep=Amortisation of software
A|Studio rent deposit|LL_AS022|2400|2400|r
A|Investment in mutual funds|LL_AS019|2000|3000|r
A|Sundry debtors - less than six months|LL_AS034|11800|13400|n=Trade receivables
A|Sundry debtors - more than six months|LL_AS035|760|890|n=Trade receivables
A|Provision for doubtful debts|LL_AS111|-380|0|dep=Provision for doubtful debts (charge) n=Trade receivables
A|Cash in hand|LL_AS036|62|58|c
A|Cauvery Bank - current account|LL_AS037|0|0|c bank
A|Fixed deposit - nine months|LL_AS038|1500|2000|r
A|Advances to vendors|LL_AS039|540|610|
A|Prepaid expenses|LL_AS040|290|330|
A|GST input credit|LL_AS043|430|510|
I|Design fees - interiors|LL_PL002|39800|45600|n=Revenue from operations
I|Design fees - graphics and signage|LL_PL002|12900|14800|n=Revenue from operations
I|Interest on fixed deposits|LL_PL005|95|130|
I|Gain on redemption of mutual funds|LL_PL007|60|85|
X|Salaries to designers|LL_PL015|16400|18700|
X|Contribution to PF|LL_PL016|1240|1410|
X|Gratuity|LL_PL017|150|170|
X|Staff welfare|LL_PL018|380|430|
X|Interest on vehicle loan|LL_PL019|185|140|
X|Interest on partners capital|LL_PL043|900|900|r
X|Bank charges|LL_PL021|28|33|
X|Depreciation|LL_PL023|1350|1580|
X|Amortisation of software|LL_PL024|420|480|
X|Studio rent|LL_PL026|4800|5040|r
X|Electricity|LL_PL025|620|690|
X|Repairs and maintenance|LL_PL027|410|460|
X|Professional and legal fees|LL_PL030|540|610|
X|Audit fees|LL_PL031|150|160|r
X|Advertisement|LL_PL032|480|560|
X|Travelling to sites|LL_PL034|1320|1490|
X|Printing and stationery|LL_PL035|690|760|
X|Telephone and internet|LL_PL036|240|265|
X|Provision for doubtful debts (charge)|LL_PL102|70|85|
X|Miscellaneous expenses|LL_PL039|330|370|
X|Remuneration to working partners|LL_PL040|7200|8100|r
T|Income tax|LL_PL046|3200|3750|
""", nature="designs interiors, graphics and signage")

case("partnership", "Malhotra Hardware Stores", "PARTNERSHIP", "", "rupee",
     ("Depreciation on the new delivery van for March, not charged in the books", 46200, "Depreciation", "Accumulated depreciation"), """
L|Fixed capital - Mr Rohit Malhotra|PT_EL001|4000|4000|r n=Partners' capital accounts
L|Fixed capital - Ms Kavita Malhotra|PT_EL001|3000|3000|r n=Partners' capital accounts
L|Current account opening - Mr Rohit Malhotra|PT_EL002|2850|0|open=6
L|Current account opening - Ms Kavita Malhotra|PT_EL002|1640|0|open=4
L|Interest and salary credited - Mr Rohit Malhotra|NC_EL002|1680|1800|m r to=Current account opening - Mr Rohit Malhotra
L|Interest and salary credited - Ms Kavita Malhotra|NC_EL002|1260|1350|m r to=Current account opening - Ms Kavita Malhotra
L|Drawings - Mr Rohit Malhotra|NC_AS003|-2900|-3300|m to=Current account opening - Mr Rohit Malhotra
L|Drawings - Ms Kavita Malhotra|NC_AS003|-2050|-2350|m to=Current account opening - Ms Kavita Malhotra
L|Term loan - Yamuna Co-operative Bank (godown)|PT_EL008|5000|3800|r
L|Term loan - instalments due within a year|PT_EL127|1200|1200|r
L|Unsecured loan - Mr Harish Malhotra (relative)|PT_EL123|1500|1500|r
L|Cash credit - Yamuna Co-operative Bank|PT_EL011|9400|10700|was=10900
L|Sundry creditors - micro and small enterprises|PT_EL013|2150|2480|n=Trade payables
L|Sundry creditors - tools and paints|NC_EL007|13900|15600|n=Trade payables
L|GST payable|NC_EL010|430|510|
L|TDS payable|NC_EL010|65|78|
L|Outstanding expenses|NC_EL008|520|590|
L|Advances from contractors|NC_EL009|740|860|
L|Provision for income tax (net of advance tax)|NC_EL011|250|300|
A|Godown building|PT_AS134|8900|8900|r n=Property, plant and equipment
A|Racks and lifting tackle|PT_AS135|1750|1980|n=Property, plant and equipment
A|Furniture and counters|PT_AS136|1320|1410|n=Property, plant and equipment
A|Delivery vans|PT_AS137|2600|3700|n=Property, plant and equipment
A|Computers and billing machines|PT_AS138|480|560|n=Property, plant and equipment
A|Accumulated depreciation|PT_AS001|-4300|0|dep=Depreciation n=Property, plant and equipment
A|Shop rent deposit|PT_AS141|900|900|r
A|Stock-in-trade|NC_AS017|23600|26900|n=Inventories
A|Sundry debtors - less than six months|NC_AS018|15200|17100|was=12300 n=Trade receivables
A|Sundry debtors - more than six months|PT_AS005|840|960|n=Trade receivables
A|Cash in hand|NC_AS015|140|165|c
A|Yamuna Co-operative Bank - current account|NC_AS016|0|0|c bank
A|Advances to suppliers|NC_AS019|910|1040|
A|GST input credit|NC_AS020|480|560|
I|Sales - hardware and tools|NC_IN001|118600|132400|n=Revenue from operations
I|Sales - paints and sanitaryware|NC_IN001|46300|52700|n=Revenue from operations
I|Discount received from suppliers|PT_IN101|620|710|
I|Interest on security deposits|PT_PL101|55|60|
X|Opening stock|NC_EX003|21400|0|first=Stock-in-trade
X|Closing stock|NC_IN005|0|0|last=Stock-in-trade
X|Purchases - hardware and tools|NC_EX004|98900|111300|
X|Purchases - paints and sanitaryware|NC_EX004|38800|44600|
X|Salaries and wages|NC_EX006|7600|8400|
X|Interest on term loan and cash credit|NC_EX007|1480|1510|
X|Bank charges|NC_EX007|95|108|
X|Interest on partners capital|PT_EX005|840|840|r
X|Depreciation|NC_EX008|690|830|
X|Shop rent|PT_EX101|1800|1920|r
X|Electricity|PT_EX102|410|460|
X|Freight and cartage|PT_EX106|1650|1840|
X|Repairs and maintenance|PT_EX103|380|420|
X|Insurance|PT_EX104|165|180|
X|Accounting and audit fees|PT_EX110|150|165|r
X|Telephone and printing|PT_EX108|210|235|
X|Salary to working partners|PT_EX004|2100|2310|r
T|Income tax|PT_EX007|1900|2250|
""", nature="sells hardware, tools, paints and sanitaryware")

case("proprietorship", "Fernandes Marine Supplies", "PROPRIETORSHIP", "", "rupee",
     ("Shop rent of March not provided for", 95000, "Shop and jetty rent", "Outstanding expenses"), """
L|Capital account - Mr Anthony Fernandes|NC_EL001|6840|0|open=1
L|Capital introduced|PR_EL007|300|750|m r
L|Drawings|NC_AS003|-1650|-1920|m
L|Life insurance premium paid (personal)|NC_AS003|-120|-120|m r
L|Boat loan - Zuari Bank|PR_EL005|2200|1600|r
L|Boat loan - instalments due within a year|PR_EL127|600|600|r
L|Loan from Mrs Maria Fernandes (relative)|PR_EL123|600|600|r
L|Overdraft - Zuari Bank|PR_EL009|3100|3450|
L|Sundry creditors - micro and small enterprises|PR_EL011|720|810|n=Trade payables
L|Sundry creditors - engines and ropes|NC_EL007|5240|5890|n=Trade payables
L|GST payable|NC_EL010|215|248|
L|Outstanding expenses|NC_EL008|310|345|
L|Advances from boat owners|NC_EL009|460|520|
A|Service boat|PR_AS137|4200|4200|r n=Property, plant and equipment
A|Workshop tools and hoist|PR_AS135|1380|1610|n=Property, plant and equipment
A|Furniture and fixtures|PR_AS136|540|590|n=Property, plant and equipment
A|Office equipment|PR_AS138|360|410|n=Property, plant and equipment
A|Accumulated depreciation|PR_AS005|-2150|0|dep=Depreciation n=Property, plant and equipment
A|Shop deposit|PR_AS141|500|500|r
A|Closing stock of marine goods|NC_AS017|7900|8850|n=Inventories
A|Sundry debtors - less than six months|NC_AS018|5600|6350|n=Trade receivables
A|Sundry debtors - more than six months|PR_AS007|310|360|n=Trade receivables
A|Cash in hand|NC_AS015|85|96|c
A|Zuari Bank - savings account|NC_AS016|0|0|c bank
A|Advances to suppliers|NC_AS019|420|480|
A|Prepaid insurance of boat|NC_AS020|65|72|
A|GST input credit|NC_AS020|190|225|
I|Sales - engines and spares|NC_IN001|38400|43900|n=Revenue from operations
I|Sales - ropes, nets and paints|NC_IN001|14700|16300|n=Revenue from operations
I|Repair and servicing income|PR_PL149|2600|3100|n=Revenue from operations
I|Commission received|PR_IN102|240|285|
I|Interest on savings account|PR_PL101|38|44|
X|Opening stock|NC_EX003|7100|0|first=Closing stock of marine goods
X|Closing stock of the year|NC_IN005|0|0|last=Closing stock of marine goods
X|Purchases|NC_EX004|45100|51600|
X|Salaries and wages|NC_EX006|2950|3280|
X|Interest on boat loan and overdraft|NC_EX007|610|590|
X|Bank charges|NC_EX007|32|36|
X|Depreciation|NC_EX008|480|520|
X|Shop and jetty rent|PR_EX101|1080|1045|r
X|Electricity and water|PR_EX102|190|215|
X|Fuel for service boat|PR_EX102|540|610|
X|Insurance|PR_EX104|125|138|
X|Repairs|PR_EX103|230|260|
X|Printing, telephone and internet|PR_EX108|95|108|
X|Accounting and audit fees|PR_EX110|85|90|r
X|Miscellaneous expenses|NC_EX009|140|160|
""", nature="sells and repairs marine engines, ropes and nets")

case("trust", "Shantivan Hospital Trust", "TRUST", "", "lakh",
     ("Gratuity of the nursing staff for the year, not provided for", 412000, "Contribution to PF, ESI and gratuity", "Provision for gratuity"), """
L|Corpus fund - balance brought forward|TR_EL001|42000|0|open=0 r n=Corpus fund
L|Corpus donations received|TR_EL027|3000|4500|m r to=Corpus fund - balance brought forward n=Corpus fund
L|Building fund|TR_EL003|18000|21000|r
L|Free treatment fund|TR_EL028|5200|6100|
L|General reserve|TR_EL029|7500|7500|r
L|Income and expenditure account - balance brought forward|TR_EL002|38600|0|open=1
L|Capital grant - state health mission|TR_EL020|9400|8800|r
L|Secured loan - Nilgiri Gramin Bank (diagnostic block)|TR_EL026|11500|9000|r
L|Current maturities of secured loan - Nilgiri Gramin Bank|TR_EL104|2500|2500|r
L|Loan from managing trustee - Dr Meenakshi Raman|TR_EL005|3000|3000|r
L|Outstanding expenses|TR_EL006|2140|2410|
L|Sundry creditors - medicines and supplies|TR_EL030|8650|9720|
L|Advances received from patients|TR_EL031|1320|1510|
L|Provision for gratuity|TR_EL103|3700|4200|
L|Provision for gratuity - due within a year|TR_EL101|600|700|
A|Hospital land|TR_AS102|16000|16000|r n=Fixed assets
A|Hospital building|TR_AS103|64000|68500|was=60700 n=Fixed assets
A|Medical equipment|TR_AS104|46800|54300|was=37800 n=Fixed assets
A|Ambulances|TR_AS106|5600|7100|n=Fixed assets
A|Furniture and beds|TR_AS105|6900|7500|n=Fixed assets
A|Accumulated depreciation|TR_AS032|-41200|0|dep=Depreciation n=Fixed assets
A|Capital work-in-progress - diagnostic block|TR_AS101|8200|11900|
A|Fixed deposits - corpus|TR_AS008|30000|33000|r
A|Government securities - corpus|TR_AS021|8000|8000|r
A|Other investments - bonds|TR_AS022|5000|5000|r
A|Cash in hand|TR_AS009|180|205|c
A|Nilgiri Gramin Bank - savings account|TR_AS010|0|0|c bank
A|FCRA designated bank account|TR_AS023|2600|3100|c
A|Receivable from patients and insurers|TR_AS033|7900|8950|
A|State grant receivable|TR_AS024|2400|2900|
A|Advances to staff|TR_AS034|430|490|
A|Interest accrued on deposits|TR_AS112|1100|1260|
A|Prepaid insurance|TR_AS035|390|440|
I|Hospital fees - outpatient|TR_IN017|34600|39100|n=Programme / activity income
I|Hospital fees - inpatient|TR_IN017|72900|82400|n=Programme / activity income
I|Diagnostic charges|TR_IN017|18200|21300|n=Programme / activity income
I|State health mission grant|TR_IN010|9800|10900|
I|CSR contribution - dialysis unit|TR_IN011|6000|7500|r
I|Foreign contribution - Friends of Shantivan|TR_IN012|4200|4800|
I|General donations|TR_IN014|5100|5900|
I|Interest on fixed deposits|TR_IN004|2700|3000|
X|Salaries - doctors and nurses|TR_EX012|61800|69400|
X|Salaries - office staff|TR_EX012|8900|9800|
X|Contribution to PF, ESI and gratuity|TR_EX013|6700|7500|
X|Medicines and consumables|TR_EX010|36200|41300|
X|Patient food and linen|TR_EX010|4800|5400|
X|Free treatment camps|TR_EX011|5900|6800|
X|Administrative expenses|TR_EX003|3100|3500|
X|Repairs to equipment|TR_EX003|2700|3050|
X|Insurance|TR_EX003|640|720|
X|Electricity and water|TR_EX014|5300|5900|
X|Audit fees|TR_EX015|180|200|r
X|Professional charges|TR_EX015|420|480|
X|Interest on secured loan|TR_EX101|1290|1080|
X|Depreciation|TR_EX004|7600|8500|
""", nature="runs a charitable hospital", rp=True)

case("npo", "Himalaya Folk Arts Society", "NPO", "", "thousand",
     ("Artists' fees of the March festival not provided for", 118500, "Artists' fees and festival costs", "Outstanding expenses"), """
L|Corpus fund - balance brought forward|TR_EL001|2500|0|open=0 r n=Corpus fund
L|Corpus donation received during the year|TR_EL027|250|400|m r to=Corpus fund - balance brought forward n=Corpus fund
L|Museum project fund|TR_EL028|1800|1450|r
L|Income and expenditure account - balance brought forward|TR_EL002|1960|0|open=1
L|Capital grant - ministry of culture|TR_EL020|900|810|r
L|Outstanding expenses|TR_EL006|164|187|
L|Sundry creditors|TR_EL030|236|271|
L|Subscriptions received in advance|TR_EL031|88|96|
A|Gallery building|TR_AS103|2100|2100|r n=Fixed assets
A|Musical instruments and costumes|TR_AS108|1240|1395|n=Fixed assets
A|Furniture and display cases|TR_AS105|460|520|n=Fixed assets
A|Computers and sound system|TR_AS107|385|430|n=Fixed assets
A|Accumulated depreciation|TR_AS032|-1180|0|dep=Depreciation n=Fixed assets
A|Fixed deposit - corpus|TR_AS008|2500|2750|r
A|Fixed deposit - other|TR_AS022|900|900|r
A|Cash in hand|TR_AS009|34|29|c
A|Doon Valley Bank - savings account|TR_AS010|0|0|c bank
A|Ministry grant receivable|TR_AS024|310|365|
A|Advances to festival coordinators|TR_AS025|140|155|
A|Interest accrued on deposits|TR_AS112|96|108|
A|Prepaid hall rent|TR_AS035|45|50|
I|Grant - ministry of culture|TR_IN010|2150|2400|
I|CSR contribution - craft training|TR_IN011|1200|1350|r
I|Donations from public|TR_IN014|780|860|
I|Membership subscriptions|TR_IN016|410|445|
I|Workshop and class fees|TR_IN015|690|770|
I|Interest on fixed deposits|TR_IN004|225|248|
X|Salaries to staff|TR_EX012|1460|1610|
X|Contribution to PF|TR_EX013|124|137|
X|Artists' fees and festival costs|TR_EX010|1890|2110|
X|Craft training for villages|TR_EX011|860|950|
X|Office expenses|TR_EX003|240|265|
X|Printing of the yearly journal|TR_EX003|175|190|
X|Rent and electricity|TR_EX014|312|336|
X|Audit fees|TR_EX015|45|50|r
X|Depreciation|TR_EX004|195|215|
""", nature="keeps the folk arts of the hills alive through festivals, classes and a small museum", rp=True)

case("aop", "Palmgrove Apartment Owners Association", "AOP_BOI", "", "rupee",
     ("Audit fee of the year not provided for", 35000, "Audit fees", "Outstanding expenses"), """
L|Members fund - balance brought forward|AO_EL001|3150|0|open=1
L|Sinking fund|AO_EL002|4200|4800|r
L|Repairs fund - lifts and painting|AO_EL017|1600|1850|r
L|Security deposits from members|AO_EL006|960|960|r
L|Maintenance received in advance|AO_EL008|215|248|
L|Outstanding expenses|AO_EL007|184|203|
L|Sundry creditors|AO_EL020|326|361|
L|TDS payable|AO_EL019|22|25|
L|Provision for income tax (net of TDS)|AO_EL101|48|53|
A|Diesel generator|AO_AS108|1450|1450|r n=Property, plant and equipment
A|CCTV and gym equipment|AO_AS108|820|985|n=Property, plant and equipment
A|Furniture of the club house|AO_AS109|310|340|n=Property, plant and equipment
A|Accumulated depreciation|AO_AS016|-960|0|dep=Depreciation n=Property, plant and equipment
A|Fixed deposits - sinking fund|AO_AS010|4200|4800|r
A|Electricity deposit|AO_AS105|240|240|r
A|Cash in hand|AO_AS011|18|21|c
A|Vembanad Bank - savings account|AO_AS012|0|0|c bank
A|Fixed deposit - eight months|AO_AS103|800|900|r
A|Maintenance dues receivable|AO_AS013|585|642|n=Trade receivables
A|Advances to contractors|AO_AS014|75|82|
A|Prepaid insurance and lift contract|AO_AS015|92|101|
I|Maintenance charges from members|AO_IN001|6240|6860|r n=Revenue from operations
I|Water charges recovered|AO_IN013|415|452|n=Revenue from operations
I|Hall rental income|AO_IN011|186|214|n=Revenue from operations
I|Car parking charges|AO_IN010|264|288|
I|Interest on fixed deposits|AO_IN002|338|372|
I|Late payment charges|AO_IN014|41|46|
X|Salaries - manager and electrician|AO_EX001|1080|1190|
X|Security and housekeeping contract|AO_EX010|2160|2370|
X|Electricity - common areas|AO_EX011|985|1070|
X|Water charges - tankers|AO_EX016|462|505|
X|Lift and pump maintenance|AO_EX012|388|421|
X|Civil repairs|AO_EX013|510|640|
X|Garden maintenance|AO_EX017|175|190|
X|Insurance and office expenses|AO_EX003|208|226|
X|Printing and postage|AO_EX014|38|42|
X|Audit fees|AO_EX015|35|0|r
X|Bank charges|AO_EX018|6|7|
X|Depreciation|AO_EX004|195|212|
T|Income tax on interest|AO_EX102|96|108|
""", nature="looks after the common areas of an apartment block for its members", rp=True)

case("company_small", "Brightloom Textiles Private Limited", "COMPANY", "I", "rupee",
     ("Interest under section 16 of the MSMED Act on dues to Selvam Yarns paid late", 68400,
      "Interest on delayed payment to MSME", "Interest payable to MSME suppliers"), """
L|Equity share capital - 2,50,000 shares of Rs 10|CO_EL001|2500|2500|r
L|Profit and loss account - balance brought forward|CO_EL007|1980|0|open=1
L|Term loan - Vaigai Bank (looms)|CO_EL010|4600|3600|r
L|Unsecured loan from director - Mrs Selvi Murugan|CO_EL014|1800|2900|r
L|Cash credit - Vaigai Bank|CO_EL020|3150|3680|
L|Current maturities of term loan - looms|CO_EL022|1000|1000|r
L|Selvam Yarns - micro enterprise creditor|CO_EL025|1240|2160|n=Trade payables
L|Sundry creditors - dyes and others|CO_EL026|1870|2140|n=Trade payables
L|TDS payable|CO_EL028|42|47|
L|PF and ESI payable|CO_EL028|58|63|
L|Wages payable|CO_EL029|286|324|
L|Expenses payable|CO_EL031|172|196|
L|Interest payable to MSME suppliers|CO_EL118|24|38|
A|Power looms|CO_AS004|9400|9650|n=Property, plant and equipment
A|Furniture and fixtures|CO_AS005|320|320|r n=Property, plant and equipment
A|Computers|CO_AS008|185|205|n=Property, plant and equipment
A|Accumulated depreciation|CO_AS046|-3650|0|dep=Depreciation n=Property, plant and equipment
A|Electricity deposit|CO_AS022|280|280|r
A|Stock of yarn|CO_AS028|2150|2380|n=Inventories
A|Stock of grey fabric|CO_AS030|2640|2960|n=Inventories
A|Sundry debtors - less than six months|CO_AS033|4850|4420|n=Trade receivables
A|Sundry debtors - more than six months|CO_AS034|360|610|n=Trade receivables
A|Cash in hand|CO_AS035|38|31|c
A|Vaigai Bank - current account|CO_AS036|0|0|c bank
A|Advances to job workers|CO_AS038|165|184|
A|Prepaid insurance|CO_AS039|36|41|
A|TDS receivable|CO_AS040|72|64|
A|GST input tax credit|CO_AS042|248|283|
I|Sale of grey fabric|CO_PL001|32600|27900|n=Revenue from operations
I|Job work income|CO_PL002|1850|1420|n=Revenue from operations
I|Interest on electricity deposit|CO_PL005|17|18|
X|Opening stock of yarn|CO_PL103|1980|0|first=Stock of yarn
X|Purchase of yarn|CO_PL104|20900|18750|
X|Closing stock of yarn|CO_PL105|0|0|last=Stock of yarn
X|Opening stock of grey fabric|CO_PL015|2410|0|first=Stock of grey fabric
X|Closing stock of grey fabric|CO_PL018|0|0|last=Stock of grey fabric
X|Wages to weavers|CO_PL021|4650|4780|
X|Contribution to PF and ESI|CO_PL023|512|528|
X|Staff welfare|CO_PL026|96|102|
X|Directors remuneration|CO_PL027|900|900|r
X|Interest on term loan|CO_PL028|560|470|
X|Interest on cash credit|CO_PL029|342|391|
X|Interest on delayed payment to MSME|CO_PL032|24|38|
X|Bank charges|CO_PL031|18|21|
X|Depreciation|CO_PL033|890|940|
X|Power charges for looms|CO_PL035|2140|2210|
X|Repairs to looms|CO_PL036|410|465|
X|Rent of shed|CO_PL039|720|756|r
X|Insurance|CO_PL041|62|66|
X|Freight and cartage|CO_PL049|385|352|
X|Sales commission|CO_PL048|290|246|
X|Audit fees|CO_PL046|60|65|r
X|Professional fees|CO_PL045|85|92|
X|Miscellaneous expenses|CO_PL057|118|126|
""", nature="weaves and sells grey fabric", small=True)


def odd(name, year, thousands, is_round):
    """The amount in paise, with odd rupees and paise as real books have."""
    if is_round or not thousands:
        return thousands * 100_000
    sign = 1 if thousands > 0 else -1
    return thousands * 100_000 + sign * (zlib.crc32(f"{name}{year}".encode()) % 99_900)


def books(c):
    """Every ledger with its closing balances of both years and its opening balance, debit positive, in paise."""
    out = []
    for text in c["rows"].strip().splitlines():
        kind, name, code, py, cy, marks = text.split("|")
        marks, _, note = (" " + marks).partition(" n=")
        # A mark with a name takes the rest of the line.
        named = next((k for k in ("to", "dep", "first", "last", "tax") if k + "=" in marks), None)
        value = marks.split(named + "=", 1)[1].strip() if named else None
        words = (marks.split(named + "=", 1)[0] if named else marks).split()
        side = 1 if kind in "AXTP" else -1
        amounts = [side * odd(name, y, int(v), "r" in words) for y, v in (("cy", cy), ("py", py))]
        out.append(dict(kind=kind, name=name, code=code, cy=amounts[0], py=amounts[1], note=note or None, cash="c" in words, moves="m" in words, bank="bank" in words, link=(named, value),
                        parts=next((int(w[5:]) for w in words if w.startswith("open=")), None),
                        was=next((side * odd(name, "ppy", int(w[4:]), "r" in words) for w in words if w.startswith("was=")), None)))
    by = {l["name"]: l for l in out}
    assert len(by) == len(out), "two ledgers with one name"
    sold = c.get("sold")
    worn = {y: sold[y][1] * 100_000 if sold else 0 for y in ("cy", "py")}
    for l in out:
        how, name = l["link"]
        if how == "dep":
            l["cy"] = l["py"] - by[name]["cy"] + (worn["cy"] if sold and l["name"] == sold["worn"] else 0)
        elif how == "tax":
            l["cy"] = l["py"] - sum(by[n]["cy"] for n in name.split("+"))
        elif how in ("first", "last"):
            stock = [by[n] for n in name.split("+")]
            if how == "first":
                l["cy"] = sum(s["py"] for s in stock)
            else:
                l["cy"], l["py"] = (-sum(s[y] for s in stock) for y in ("cy", "py"))
    # The accounts of the owners open with last year's result and last year's movements.
    flows = [l for l in out if l["kind"] in "IXTOP" or l["moves"]]
    owners = [l for l in out if l["parts"] is not None]
    for l in owners:
        l["cy"] = l["py"] + sum(f["py"] for f in flows if f["moves"] and f["link"][1] == l["name"])
    left = sum(f["py"] for f in flows if not (f["moves"] and f["link"][0] == "to"))
    whole = sum(l["parts"] for l in owners)
    last = [l for l in owners if l["parts"]][-1]
    for l in owners:
        share = left * l["parts"] // whole if l is not last else left - sum(left * o["parts"] // whole for o in owners if o is not last)
        l["cy"] += share
    for l in out:
        l["ppy"] = earlier(l, by, worn["py"] if sold and l["name"] == sold["worn"] else 0)
    bank = next(l for l in out if l["bank"])
    for y in ("cy", "py", "ppy"):
        bank[y] = -sum(l[y] for l in out if l is not bank)
        assert bank[y] > 0, f"{c['name']}: the bank is overdrawn by {bank[y] / 100:,.0f} in {y}"
        assert sum(l[y] for l in out) == 0
    for l in out:
        l["open"] = 0 if l["kind"] in "IXTOP" or l["moves"] else l["cy"] if l["parts"] is not None else l["py"]
        move, turn = l["cy"] - l["open"], 0
        # Accounts that turn over in the year carry more on both sides than the net change.
        if l["cash"] or "debtor" in l["name"].lower() or "creditor" in l["name"].lower() or "payable" in l["name"].lower():
            turn = 6 * max(abs(l["cy"]), abs(l["open"]))
        l["dr"], l["cr"] = turn + max(move, 0), turn + max(-move, 0)
        assert l["open"] + l["dr"] - l["cr"] == l["cy"]
    assert sum(l["open"] for l in out) == 0, c["name"]
    return out


def earlier(l, by, sold):
    """The balance at the end of the year before last. What moves by a known charge goes back by it; an account of the
    owners stands before last year's result; any other balance was smaller or larger by about as much as it moved since."""
    how, name = l["link"]
    if l["kind"] in "IXTOP" or l["moves"] or l["bank"]:
        return 0
    if l["parts"] is not None:
        return l["py"]
    if l["was"] is not None:
        return l["was"]
    if how == "dep":
        return l["py"] + by[name]["py"] - sold
    if how == "tax":
        return l["py"] + sum(by[n]["py"] for n in name.split("+"))
    first = next((x for x in by.values() if x["link"][0] == "first" and l["name"] in x["link"][1].split("+")), None)
    if first:
        stock = [by[n] for n in first["link"][1].split("+")]
        share = lambda s: first["py"] * s["py"] // sum(x["py"] for x in stock)
        return share(l) if l is not stock[-1] else first["py"] - sum(share(s) for s in stock[:-1])
    back = l["py"] - (l["cy"] - l["py"]) * (10 if l["cy"] % 100_000 == 0 and l["py"] % 100_000 == 0 else 8) // 10
    return back if abs(back) >= abs(l["py"]) * 2 // 5 and (back > 0) == (l["py"] > 0) else l["py"]


def figures(ledgers, entry=()):
    """The answer key: sums over the kinds of the list above."""
    out = {}
    for y in ("cy", "py"):
        extra = {name: v for name, v in entry} if y == "cy" else {}
        amount = lambda l: l[y] + extra.get(l["name"], 0)
        of = lambda kinds: sum(amount(l) for l in ledgers if l["kind"] in kinds)
        before, tax = -of("IX"), of("T")
        after = before - tax
        notes = {}
        for l in ledgers:
            if l["note"]:
                notes[l["note"]] = notes.get(l["note"], 0) + amount(l) * (1 if l["kind"] in "AX" else -1)
        out[y] = dict(total_assets=of("A"), total_other_side=-of("L") + after - of("O") - of("P"), income=-of("I"), before_tax=before, after_tax=after, other_comprehensive=-of("O"),
                      closing_cash=sum(amount(l) for l in ledgers if l["cash"]), notes=notes)
        assert out[y]["total_assets"] == out[y]["total_other_side"]
    return out


def sheet(c, ledgers, path, untallied=0):
    wb = Workbook()
    ws = wb.active
    ws.title = "Mapped_TB"
    ws.append(COLUMNS)
    for cell in ws[1]:
        cell.font, cell.fill = Font(bold=True, color="FFFFFF"), PatternFill("solid", start_color="1A237E")
        cell.alignment = Alignment(wrap_text=True, vertical="center")
    for i, l in enumerate(ledgers, 2):
        book = l["cy"] + (untallied if l["cash"] and not l["bank"] else 0)
        # Columns A to F and P stay empty: the office has not mapped the ledgers yet.
        ws.append([None] * 6 + [l["name"]] + [v / 100 for v in (l["open"], l["dr"], l["cr"], book)] + [None, None, f"=ROUND(N(K{i})+N(L{i})-N(M{i}),2)", l["py"] / 100, None])
        for col in range(8, 16):
            ws.cell(i, col).number_format = "#,##0.00;(#,##0.00);-"
    for col, width in zip("GHIJKLMNO", (52, 19, 19, 19, 19, 14, 14, 20, 19)):
        ws.column_dimensions[col].width = width
    ws.freeze_panes = "H2"
    # The same bytes every time, so that a new run changes nothing in the repository.
    wb.properties.created = wb.properties.modified = datetime.datetime(2026, 5, 1)
    wb.save(path)
    # The same data gives the same bytes, so the zip carries no clock.
    with zipfile.ZipFile(path) as z:
        parts = [(i.filename, z.read(i)) for i in z.infolist()]
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in parts:
            z.writestr(zipfile.ZipInfo(name), re.sub(rb"(<dcterms:modified[^>]*>)[^<]*", rb"\g<1>2026-05-01T00:00:00Z", data), zipfile.ZIP_DEFLATED)


def cash_book(ledgers, kind, year="cy"):
    """Receipts and payments as a cash book would show them: the balances turned back into cash, heading by heading."""
    before = {"cy": "open", "py": "ppy"}[year]
    rows, sums = dict(trust=NPO_BOOK, npo=NPO_BOOK, aop=AOP_BOOK)[kind], {}
    for l in ledgers:
        if l["cash"]:
            continue
        if l["code"] == "TR_EL028" and l[year] - l[before] > 0:
            code = "TR_RP010"  # a project fund that fell was spent on the project
        else:
            code = next((k for k, codes in rows.items() if l["code"] in codes), None)
        assert code, f"{l['name']} has no place in the cash book"
        sums[code] = sums.get(code, 0) + l[before] - l[year]
    out = {k: v if k <= dict(TR="TR_RP008", AO="AO_RP005")[k[:2]] else -v for k, v in sums.items() if v}
    assert all(v > 0 for v in out.values()), out
    return out


# Each ledger goes where its cash went. A balance of the current year is taken with the income or expense it belongs to.
NPO_BOOK = {
    "TR_RP002": ["TR_IN010", "TR_IN011", "TR_IN012", "TR_AS024", "TR_EL020", "TR_EL028"],
    "TR_RP003": ["TR_IN014", "TR_EL003"],
    "TR_RP004": ["TR_EL027", "TR_EL001", "TR_EL002", "TR_EL029"],
    "TR_RP005": ["TR_IN015", "TR_IN016", "TR_IN017", "TR_AS033", "TR_EL031"],
    "TR_RP006": ["TR_IN004", "TR_AS112"],
    "TR_RP009": ["TR_EX012", "TR_EX013", "TR_AS034", "TR_EL101", "TR_EL103"],
    "TR_RP010": ["TR_EX010", "TR_EX011", "TR_EL030", "TR_AS025"],
    "TR_RP011": ["TR_EX003", "TR_EX014", "TR_EX015", "TR_EL006", "TR_AS035"],
    "TR_RP012": ["TR_AS102", "TR_AS103", "TR_AS104", "TR_AS105", "TR_AS106", "TR_AS107", "TR_AS108", "TR_AS032", "TR_AS101", "TR_EX004"],
    "TR_RP013": ["TR_AS008", "TR_AS021", "TR_AS022"],
    "TR_RP014": ["TR_EL026", "TR_EL104", "TR_EL005"],
    "TR_RP016": ["TR_EX101"],
}
AOP_BOOK = {
    "AO_RP002": ["AO_IN001", "AO_IN013", "AO_AS013", "AO_EL008", "AO_EL001", "AO_EL002", "AO_EL017"],
    "AO_RP003": ["AO_IN010", "AO_IN011", "AO_IN002", "AO_IN014"],
    "AO_RP004": ["AO_EL006"],
    "AO_RP006": ["AO_EX001", "AO_EX010"],
    "AO_RP007": ["AO_EX011", "AO_EX016", "AO_EX012", "AO_EX013", "AO_EX017", "AO_EL020", "AO_AS014"],
    "AO_RP008": ["AO_EX003", "AO_EX014", "AO_EX015", "AO_EX018", "AO_EL007", "AO_EL019", "AO_AS015", "AO_AS105"],
    "AO_RP009": ["AO_AS108", "AO_AS109", "AO_AS016", "AO_EX004"],
    "AO_RP014": ["AO_EL101", "AO_EX102", "AO_AS101"],
    "AO_RP010": ["AO_AS010", "AO_AS103"],
}


# Each partner: opening, introduced, remuneration, interest, share of profit, withdrawn. The LLP keeps its profit in reserves.
PARTNERS = {
    "partnership": [("Mr Rohit Malhotra", 1320, 6), ("Ms Kavita Malhotra", 990, 4)],
    "llp": [("Ms Ananya Hegde", 3600, 0), ("Mr Farhan Qureshi", 2900, 0), ("Ms Tara D'Souza", 1600, 0)],
}


def partners(key, ledgers, after, y="cy", before="open"):
    """The accounts of the partners in a year. For the year before, "before" is the balance at the end of the year before last."""
    out, interest = [], next(l[y] for l in ledgers if "nterest on partners capital" in l["name"])
    capital = {n: -next(l[y] for l in ledgers if l["name"].endswith(n) and l["code"].endswith("EL001")) for n, *_ in PARTNERS[key]}
    salary, told = next(l[y] for l in ledgers if "working partners" in l["name"]), 0
    whole, given = sum(p[2] for p in PARTNERS[key]), 0
    for i, (name, pay, parts) in enumerate(PARTNERS[key]):
        mine = [l for l in ledgers if l["name"].endswith(name)]
        paid = pay * 100_000 if y == "cy" else salary * pay // sum(p[1] for p in PARTNERS[key]) if i < len(PARTNERS[key]) - 1 else salary - told
        told += paid
        opened = -sum(l[before] for l in mine)
        share = 0 if not whole else after - given if i == len(PARTNERS[key]) - 1 else after * parts // whole
        given += share
        earned = interest * capital[name] // sum(capital.values())
        closing = -sum(l[y] for l in mine) + share
        out.append(dict(name=name, amounts=[opened, 0, paid, earned, share, opened + paid + earned + share - closing]))
    return out


def dates():
    """Assumed dates of each case, after 31 March 2026. The limit is worked out here from the section, not taken from the program."""
    day = datetime.date.fromisoformat
    company, llp, tax = "Companies Act 2013", "LLP Act 2008", "Income-tax Act 1961"

    def add(d, months=0, days=0):
        y, m = divmod(d.month - 1 + months, 12)
        first = datetime.date(d.year + y, m + 1, 1)
        after = datetime.date(first.year + first.month // 12, first.month % 12 + 1, 1)
        return min(first + datetime.timedelta(d.day - 1), after - datetime.timedelta(1)) + datetime.timedelta(days)

    close = day("2026-03-31")

    def of_company(approved, notice, agm, last, adt, aoc, mgt, itr, audit=None, clear=21, small=False):
        a, one = day(agm), "Companies Act 2013, section "
        rows = [
            ("The Board approves the statements", approved, agm, "134(1)", "Before the auditor signs and before the notice goes out", "board_approval_date", None),
            ("The auditor signs the report", approved, agm, "143(2) and 134(1)", "On the day of approval, never before it", "report_date", None),
            ("The Board's report is signed", approved, agm, "134(3)", "With the auditor's report before the Board", "board_report_date", None),
            ("Notice of the meeting", notice, str(a - datetime.timedelta(clear + 1)), "101(1)", f"{clear} clear days before the meeting", "notice_date", "notice" if clear == 21 else "notice_s8"),
            ("Annual general meeting", agm, str(add(close, 6)), "96(1)", "Six months from the year end and fifteen months from the last meeting", "agm_date", "agm"),
            ("The last meeting", last, "2025-09-30", "96(1)", "Of the year before", "previous_agm_date", None),
            ("ADT-1", adt, str(add(a, days=15)), "139(1)", "Fifteen days from the meeting that appointed the auditor", None, "adt1"),
            ("AOC-4", aoc, str(add(a, days=30)), "137(1)", "Thirty days from the meeting", None, "aoc4"),
            ("MGT-7A" if small else "MGT-7", mgt, str(add(a, days=60)), "92(4)", "Sixty days from the meeting", None, "mgt7"),
        ]
        rows = [(w, d, l, one + s, r, k, p) for w, d, l, s, r, k, p in rows]
        assert add(day(last), 15) >= a
        return rows + of_tax(itr, audit, "return_company")

    def of_tax(itr, audit, row, form="Form 3CA or 3CB with 3CD", section="section 44AB", program="tax_audit"):
        limit = {"return_company": "2026-10-31", "return_audited": "2026-10-31", "return_other": "2026-07-31"}[row]
        out = [(form, audit, "2026-09-30", f"{tax}, {section}", "One month before the return. CBDT Circular 07/2026 gives until 21-10-2026, which is not used here", None, program)] if audit else []
        return out + [("Income-tax return", itr, limit, f"{tax}, section 139(1)", "The day in the Act, without the extension", None, row)]

    owners = lambda who, d, limit, law, why: ("Accounts approved by " + who, d, limit, law, why, None, None)
    signs = lambda d, limit, law: ("The auditor signs the report", d, limit, law, "After the approval and before the tax audit report", "report_date", None)
    all_ = {
        "company_as": of_company("2026-07-31", "2026-08-03", "2026-08-28", "2025-08-29", "2026-09-07", "2026-09-18", "2026-10-16", "2026-10-26", "2026-09-28"),
        "company_indas": of_company("2026-05-28", "2026-07-20", "2026-08-20", "2025-09-11", "2026-09-01", "2026-09-15", "2026-10-14", "2026-10-23", "2026-09-25"),
        "section8": of_company("2026-08-10", "2026-09-11", "2026-09-28", "2025-09-22", "2026-10-09", "2026-10-23", "2026-11-20", "2026-10-28", clear=14)
        + [("Form 10B or 10BB", "2026-09-24", "2026-09-30", f"{tax}, section 12A(1)(b)", "A section 8 company registered under section 12AB files the audit report of a trust", None, None)],
        "company_small": of_company("2026-08-14", "2026-08-18", "2026-09-18", "2025-09-19", "2026-09-28", "2026-10-12", "2026-11-10", "2026-10-29", small=True),
        "llp": [
            ("Form 11, annual return", "2026-05-28", str(add(close, days=60)), f"{llp}, section 35; rule 25", "Sixty days from the year end", None, "llp11"),
            owners("the partners", "2026-08-14", str(add(close, 6)), f"{llp}, section 34(2)", "With the Statement of Account and Solvency"),
            ("Statement of Account and Solvency", "2026-08-14", str(add(close, 6)), f"{llp}, section 34(2)", "Six months from the year end", None, "llp_sas"),
            signs("2026-08-14", str(add(close, 6)), f"{llp}, section 34(4); rule 24(8)"),
            ("Form 8", "2026-10-12", str(add(add(close, 6), days=30)), f"{llp}, section 34(3); rule 24", "Thirty days from the end of those six months", None, "llp8"),
        ] + of_tax("2026-10-23", "2026-09-25", "return_audited"),
        "partnership": [owners("the partners", "2026-08-28", "2026-09-30", f"{tax}, section 44AB", "Turnover above ten crore rupees, so the accounts are audited"), signs("2026-09-22", "2026-09-30", f"{tax}, section 44AB")] + of_tax("2026-10-26", "2026-09-22", "return_audited"),
        "proprietorship": [owners("the proprietor", "2026-08-31", "2026-09-30", f"{tax}, section 44AB", "Turnover above one crore rupees with more than five per cent in cash"), signs("2026-09-21", "2026-09-30", f"{tax}, section 44AB")] + of_tax("2026-10-22", "2026-09-21", "return_audited"),
        "trust": [owners("the trustees", "2026-08-21", "2026-09-30", f"{tax}, section 12A(1)(b)", "The trust deed asks for audited accounts"), signs("2026-09-24", "2026-09-30", f"{tax}, section 12A(1)(b)")]
        + of_tax("2026-10-23", "2026-09-24", "return_audited", "Form 10B", "section 12A(1)(b); rule 17B", "trust_audit"),
        "npo": [owners("the governing body", "2026-08-07", "2026-09-30", f"{tax}, section 12A(1)(b)", "Then the general body, as the law of the State and the bye-laws say"), signs("2026-09-18", "2026-09-30", f"{tax}, section 12A(1)(b)")]
        + of_tax("2026-10-20", "2026-09-18", "return_audited", "Form 10BB", "section 12A(1)(b); rule 17B", "trust_audit"),
        "aop": [owners("the managing committee", "2026-05-29", "2026-07-31", f"{tax}, section 139(1)", "The bye-laws ask for audited accounts; no law does"), signs("2026-06-12", "2026-07-31", f"{tax}, section 139(1)")] + of_tax("2026-07-24", None, "return_other"),
    }
    out = {}
    for key, rows in all_.items():
        out[key] = [dict(zip(("what", "date", "limit", "section", "reason", "answer", "program"), r)) for r in rows]
        for r in out[key]:
            assert r["date"] <= r["limit"], (key, r)
            assert day(r["date"]).weekday() < 5, (key, r, "not a working day")
    return out


def sale(sold, by, year):
    """Cost and depreciation of the assets sold, and the money received: what they stood at and the profit."""
    gross, worn = (v * 100_000 for v in sold[year])
    return gross, worn, gross - worn - by[sold["gain"]][year]


def main():
    keys = {}
    for key, c in CASES.items():
        ledgers = books(c)
        narration, rupees, debit, credit = c["entry"]
        by = {l["name"]: l for l in ledgers}
        entry = [(debit, rupees * 100), (credit, -rupees * 100)]
        sheet(c, ledgers, HERE / f"{key}.xlsx")
        keys[key] = dict(
            name=c["name"], entity=c["entity"], division=c["division"], unit=c["unit"], nature=c["nature"], public=c.get("public", False), small=c.get("small", False),
            ledgers=[dict(name=l["name"], code=l["code"], cy=l["cy"], py=l["py"], ppy=l["ppy"]) for l in ledgers],
            entry=dict(narration=narration, lines=[dict(name=n, code=by[n]["code"], cy=v) for n, v in entry]),
            before=figures(ledgers), after=figures(ledgers, entry),
            opening_equity={l["code"]: -l["ppy"] for l in ledgers if l["parts"] is not None or l["code"] in ("IA_EL001", "IA_EL002", "IA_EL003")},
            **({"partners": partners(key, ledgers, figures(ledgers, entry)["cy"]["after_tax"]), "partners_py": partners(key, ledgers, figures(ledgers)["py"]["after_tax"], "py", "ppy")} if key in PARTNERS else {}),
            **({"cash_book": cash_book(ledgers, key), "cash_book_py": cash_book(ledgers, key, "py")} if c.get("rp") else {}),
            **({"sold": {"code": by[c["sold"]["asset"]]["code"], **{y: dict(zip(("gross", "worn", "money"), sale(c["sold"], by, y))) for y in ("cy", "py")}}} if c.get("sold") else {}),
        )
        a = keys[key]["after"]["cy"]
        print(f"{key:15} {len(ledgers)} ledgers, assets {a['total_assets'] / 100:>18,.2f}, income {a['income'] / 100:>18,.2f}, after tax {a['after_tax'] / 100:>16,.2f}, last year {keys[key]['after']['py']['after_tax'] / 100:>16,.2f}, cash {a['closing_cash'] / 100:>16,.2f}, {keys[key]['after']['py']['closing_cash'] / 100:>16,.2f}")
    # One file that is out by more than any office accepts.
    c = CASES["proprietorship"]
    sheet(c, books(c), HERE / "untallied.xlsx", untallied=12_345_00)
    (HERE / "dates.json").write_text(json.dumps(dates(), indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    (HERE / "key.json").write_text(json.dumps(keys, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
