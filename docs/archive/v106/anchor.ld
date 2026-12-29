SECTIONS { .vmloop ALIGN(4096) + 0x9f0 : { *(.text.*luaV_execute) } } INSERT BEFORE .text;
