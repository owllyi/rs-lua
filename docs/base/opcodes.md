# Lua 5.5.1 opcode index

Regenerate with `python3 tools/base_opcodes.py /path/to/lua/src`.
Numbers and source locations only. EXTRAARG is consumed by its parent.
Grouped cases and guarded returns still require behavioral verification.

|ID|Opcode|lvm.c|execute.rs|
|---:|---|---:|---|
|0|`OP_MOVE`|1239|[252](../../src/core/lvm/runtime/execute.rs#L252)|
|1|`OP_LOADI`|1244|[264](../../src/core/lvm/runtime/execute.rs#L264)|
|2|`OP_LOADF`|1250|[265](../../src/core/lvm/runtime/execute.rs#L265)|
|3|`OP_LOADK`|1256|[266](../../src/core/lvm/runtime/execute.rs#L266)|
|4|`OP_LOADKX`|1262|[267](../../src/core/lvm/runtime/execute.rs#L267)|
|5|`OP_LOADFALSE`|1269|[274](../../src/core/lvm/runtime/execute.rs#L274)|
|6|`OP_LFALSESKIP`|1274|[274](../../src/core/lvm/runtime/execute.rs#L274)|
|7|`OP_LOADTRUE`|1280|[274](../../src/core/lvm/runtime/execute.rs#L274)|
|8|`OP_LOADNIL`|1285|[278](../../src/core/lvm/runtime/execute.rs#L278)|
|9|`OP_GETUPVAL`|1293|[279](../../src/core/lvm/runtime/execute.rs#L279)|
|10|`OP_SETUPVAL`|1299|[280](../../src/core/lvm/runtime/execute.rs#L280)|
|11|`OP_GETTABUP`|1306|[285](../../src/core/lvm/runtime/execute.rs#L285)|
|12|`OP_GETTABLE`|1317|[285](../../src/core/lvm/runtime/execute.rs#L285)|
|13|`OP_GETI`|1331|[285](../../src/core/lvm/runtime/execute.rs#L285)|
|14|`OP_GETFIELD`|1344|[285](../../src/core/lvm/runtime/execute.rs#L285)|
|15|`OP_SETTABUP`|1355|[301](../../src/core/lvm/runtime/execute.rs#L301)|
|16|`OP_SETTABLE`|1368|[301](../../src/core/lvm/runtime/execute.rs#L301)|
|17|`OP_SETI`|1385|[301](../../src/core/lvm/runtime/execute.rs#L301)|
|18|`OP_SETFIELD`|1400|[301](../../src/core/lvm/runtime/execute.rs#L301)|
|19|`OP_NEWTABLE`|1413|[316](../../src/core/lvm/runtime/execute.rs#L316)|
|20|`OP_SELF`|1434|[285](../../src/core/lvm/runtime/execute.rs#L285)|
|21|`OP_ADDI`|1446|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|22|`OP_ADDK`|1450|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|23|`OP_SUBK`|1454|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|24|`OP_MULK`|1458|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|25|`OP_MODK`|1462|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|26|`OP_POWK`|1467|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|27|`OP_DIVK`|1471|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|28|`OP_IDIVK`|1475|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|29|`OP_BANDK`|1480|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|30|`OP_BORK`|1484|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|31|`OP_BXORK`|1488|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|32|`OP_SHLI`|1492|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|33|`OP_SHRI`|1502|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|34|`OP_ADD`|1512|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|35|`OP_SUB`|1516|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|36|`OP_MUL`|1520|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|37|`OP_MOD`|1524|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|38|`OP_POW`|1529|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|39|`OP_DIV`|1533|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|40|`OP_IDIV`|1537|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|41|`OP_BAND`|1542|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|42|`OP_BOR`|1546|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|43|`OP_BXOR`|1550|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|44|`OP_SHL`|1554|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|45|`OP_SHR`|1558|[372](../../src/core/lvm/runtime/execute.rs#L372)|
|46|`OP_MMBIN`|1562|[388](../../src/core/lvm/runtime/execute.rs#L388)|
|47|`OP_MMBINI`|1572|[388](../../src/core/lvm/runtime/execute.rs#L388)|
|48|`OP_MMBINK`|1582|[388](../../src/core/lvm/runtime/execute.rs#L388)|
|49|`OP_UNM`|1592|[412](../../src/core/lvm/runtime/execute.rs#L412)|
|50|`OP_BNOT`|1607|[412](../../src/core/lvm/runtime/execute.rs#L412)|
|51|`OP_NOT`|1618|[423](../../src/core/lvm/runtime/execute.rs#L423)|
|52|`OP_LEN`|1627|[427](../../src/core/lvm/runtime/execute.rs#L427)|
|53|`OP_CONCAT`|1632|[432](../../src/core/lvm/runtime/execute.rs#L432)|
|54|`OP_CLOSE`|1640|[437](../../src/core/lvm/runtime/execute.rs#L437)|
|55|`OP_TBC`|1646|[441](../../src/core/lvm/runtime/execute.rs#L441)|
|56|`OP_JMP`|1652|[445](../../src/core/lvm/runtime/execute.rs#L445)|
|57|`OP_EQ`|1656|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|58|`OP_LT`|1664|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|59|`OP_LE`|1668|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|60|`OP_EQK`|1672|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|61|`OP_EQI`|1680|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|62|`OP_LTI`|1693|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|63|`OP_LEI`|1697|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|64|`OP_GTI`|1701|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|65|`OP_GEI`|1705|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|66|`OP_TEST`|1709|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|67|`OP_TESTSET`|1715|[446](../../src/core/lvm/runtime/execute.rs#L446)|
|68|`OP_CALL`|1726|[626](../../src/core/lvm/runtime/execute.rs#L626)|
|69|`OP_TAILCALL`|1743|[647](../../src/core/lvm/runtime/execute.rs#L647)|
|70|`OP_RETURN`|1769|[713](../../src/core/lvm/runtime/execute.rs#L713)|
|71|`OP_RETURN0`|1791|[683](../../src/core/lvm/runtime/execute.rs#L683), [713](../../src/core/lvm/runtime/execute.rs#L713)|
|72|`OP_RETURN1`|1808|[696](../../src/core/lvm/runtime/execute.rs#L696), [713](../../src/core/lvm/runtime/execute.rs#L713)|
|73|`OP_FORLOOP`|1837|[490](../../src/core/lvm/runtime/execute.rs#L490)|
|74|`OP_FORPREP`|1855|[484](../../src/core/lvm/runtime/execute.rs#L484)|
|75|`OP_TFORPREP`|1862|[513](../../src/core/lvm/runtime/execute.rs#L513)|
|76|`OP_TFORCALL`|1881|[513](../../src/core/lvm/runtime/execute.rs#L513)|
|77|`OP_TFORLOOP`|1900|[513](../../src/core/lvm/runtime/execute.rs#L513)|
|78|`OP_SETLIST`|1907|[316](../../src/core/lvm/runtime/execute.rs#L316)|
|79|`OP_CLOSURE`|1935|[560](../../src/core/lvm/runtime/execute.rs#L560)|
|80|`OP_VARARG`|1942|[585](../../src/core/lvm/runtime/execute.rs#L585)|
|81|`OP_GETVARG`|1949|[585](../../src/core/lvm/runtime/execute.rs#L585)|
|82|`OP_ERRNNIL`|1955|[611](../../src/core/lvm/runtime/execute.rs#L611)|
|83|`OP_VARARGPREP`|1961|[572](../../src/core/lvm/runtime/execute.rs#L572)|
|84|`OP_EXTRAARG`|1970|[269](../../src/core/lvm/runtime/execute.rs#L269), [325](../../src/core/lvm/runtime/execute.rs#L325)|
