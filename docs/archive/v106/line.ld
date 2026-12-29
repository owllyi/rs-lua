SECTIONS { .vmloop ALIGN(64) : { *(.text.*luaV_execute) } } INSERT BEFORE .text;
