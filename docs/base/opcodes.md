# Lua 5.5.1 opcode index

Regenerate with `python3 tools/base_opcodes.py /path/to/lua/src`.
Numbers and source locations only. EXTRAARG is consumed by its parent.
Grouped cases and guarded returns still require behavioral verification.

|ID|Opcode|lvm.c|execute.rs|
|---:|---|---:|---|
|0|`OP_MOVE`|1239|[243](../../src/core/lvm/runtime/execute.rs#L243)|
|1|`OP_LOADI`|1244|[255](../../src/core/lvm/runtime/execute.rs#L255)|
|2|`OP_LOADF`|1250|[256](../../src/core/lvm/runtime/execute.rs#L256)|
|3|`OP_LOADK`|1256|[257](../../src/core/lvm/runtime/execute.rs#L257)|
|4|`OP_LOADKX`|1262|[258](../../src/core/lvm/runtime/execute.rs#L258)|
|5|`OP_LOADFALSE`|1269|[265](../../src/core/lvm/runtime/execute.rs#L265)|
|6|`OP_LFALSESKIP`|1274|[265](../../src/core/lvm/runtime/execute.rs#L265)|
|7|`OP_LOADTRUE`|1280|[265](../../src/core/lvm/runtime/execute.rs#L265)|
|8|`OP_LOADNIL`|1285|[269](../../src/core/lvm/runtime/execute.rs#L269)|
|9|`OP_GETUPVAL`|1293|[270](../../src/core/lvm/runtime/execute.rs#L270)|
|10|`OP_SETUPVAL`|1299|[271](../../src/core/lvm/runtime/execute.rs#L271)|
|11|`OP_GETTABUP`|1306|[276](../../src/core/lvm/runtime/execute.rs#L276)|
|12|`OP_GETTABLE`|1317|[276](../../src/core/lvm/runtime/execute.rs#L276)|
|13|`OP_GETI`|1331|[276](../../src/core/lvm/runtime/execute.rs#L276)|
|14|`OP_GETFIELD`|1344|[276](../../src/core/lvm/runtime/execute.rs#L276)|
|15|`OP_SETTABUP`|1355|[292](../../src/core/lvm/runtime/execute.rs#L292)|
|16|`OP_SETTABLE`|1368|[292](../../src/core/lvm/runtime/execute.rs#L292)|
|17|`OP_SETI`|1385|[292](../../src/core/lvm/runtime/execute.rs#L292)|
|18|`OP_SETFIELD`|1400|[292](../../src/core/lvm/runtime/execute.rs#L292)|
|19|`OP_NEWTABLE`|1413|[307](../../src/core/lvm/runtime/execute.rs#L307)|
|20|`OP_SELF`|1434|[276](../../src/core/lvm/runtime/execute.rs#L276)|
|21|`OP_ADDI`|1446|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|22|`OP_ADDK`|1450|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|23|`OP_SUBK`|1454|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|24|`OP_MULK`|1458|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|25|`OP_MODK`|1462|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|26|`OP_POWK`|1467|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|27|`OP_DIVK`|1471|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|28|`OP_IDIVK`|1475|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|29|`OP_BANDK`|1480|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|30|`OP_BORK`|1484|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|31|`OP_BXORK`|1488|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|32|`OP_SHLI`|1492|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|33|`OP_SHRI`|1502|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|34|`OP_ADD`|1512|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|35|`OP_SUB`|1516|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|36|`OP_MUL`|1520|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|37|`OP_MOD`|1524|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|38|`OP_POW`|1529|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|39|`OP_DIV`|1533|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|40|`OP_IDIV`|1537|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|41|`OP_BAND`|1542|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|42|`OP_BOR`|1546|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|43|`OP_BXOR`|1550|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|44|`OP_SHL`|1554|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|45|`OP_SHR`|1558|[363](../../src/core/lvm/runtime/execute.rs#L363)|
|46|`OP_MMBIN`|1562|[379](../../src/core/lvm/runtime/execute.rs#L379)|
|47|`OP_MMBINI`|1572|[379](../../src/core/lvm/runtime/execute.rs#L379)|
|48|`OP_MMBINK`|1582|[379](../../src/core/lvm/runtime/execute.rs#L379)|
|49|`OP_UNM`|1592|[403](../../src/core/lvm/runtime/execute.rs#L403)|
|50|`OP_BNOT`|1607|[403](../../src/core/lvm/runtime/execute.rs#L403)|
|51|`OP_NOT`|1618|[414](../../src/core/lvm/runtime/execute.rs#L414)|
|52|`OP_LEN`|1627|[418](../../src/core/lvm/runtime/execute.rs#L418)|
|53|`OP_CONCAT`|1632|[423](../../src/core/lvm/runtime/execute.rs#L423)|
|54|`OP_CLOSE`|1640|[428](../../src/core/lvm/runtime/execute.rs#L428)|
|55|`OP_TBC`|1646|[432](../../src/core/lvm/runtime/execute.rs#L432)|
|56|`OP_JMP`|1652|[436](../../src/core/lvm/runtime/execute.rs#L436)|
|57|`OP_EQ`|1656|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|58|`OP_LT`|1664|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|59|`OP_LE`|1668|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|60|`OP_EQK`|1672|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|61|`OP_EQI`|1680|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|62|`OP_LTI`|1693|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|63|`OP_LEI`|1697|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|64|`OP_GTI`|1701|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|65|`OP_GEI`|1705|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|66|`OP_TEST`|1709|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|67|`OP_TESTSET`|1715|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|68|`OP_CALL`|1726|[617](../../src/core/lvm/runtime/execute.rs#L617)|
|69|`OP_TAILCALL`|1743|[638](../../src/core/lvm/runtime/execute.rs#L638)|
|70|`OP_RETURN`|1769|[704](../../src/core/lvm/runtime/execute.rs#L704)|
|71|`OP_RETURN0`|1791|[674](../../src/core/lvm/runtime/execute.rs#L674), [704](../../src/core/lvm/runtime/execute.rs#L704)|
|72|`OP_RETURN1`|1808|[687](../../src/core/lvm/runtime/execute.rs#L687), [704](../../src/core/lvm/runtime/execute.rs#L704)|
|73|`OP_FORLOOP`|1837|[481](../../src/core/lvm/runtime/execute.rs#L481)|
|74|`OP_FORPREP`|1855|[475](../../src/core/lvm/runtime/execute.rs#L475)|
|75|`OP_TFORPREP`|1862|[504](../../src/core/lvm/runtime/execute.rs#L504)|
|76|`OP_TFORCALL`|1881|[504](../../src/core/lvm/runtime/execute.rs#L504)|
|77|`OP_TFORLOOP`|1900|[504](../../src/core/lvm/runtime/execute.rs#L504)|
|78|`OP_SETLIST`|1907|[307](../../src/core/lvm/runtime/execute.rs#L307)|
|79|`OP_CLOSURE`|1935|[551](../../src/core/lvm/runtime/execute.rs#L551)|
|80|`OP_VARARG`|1942|[576](../../src/core/lvm/runtime/execute.rs#L576)|
|81|`OP_GETVARG`|1949|[576](../../src/core/lvm/runtime/execute.rs#L576)|
|82|`OP_ERRNNIL`|1955|[602](../../src/core/lvm/runtime/execute.rs#L602)|
|83|`OP_VARARGPREP`|1961|[563](../../src/core/lvm/runtime/execute.rs#L563)|
|84|`OP_EXTRAARG`|1970|[260](../../src/core/lvm/runtime/execute.rs#L260), [316](../../src/core/lvm/runtime/execute.rs#L316)|
