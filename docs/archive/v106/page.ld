SECTIONS { .vmloop ALIGN(4096) : { *(.text.*luaV_execute) } } INSERT BEFORE .text;
