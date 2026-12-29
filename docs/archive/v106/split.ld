SECTIONS {
 .vmloop ALIGN(4096) : { *(.text.*luaV_execute) }
 .vmhot ALIGN(64) : { *(.text.hot.* .text._R*4core3lvm* .text._R*4core3ldo* .text._R*4core6ltable*) }
} INSERT BEFORE .text;
SECTIONS {
 .vmcold ALIGN(4096) : { *(.text.unlikely.* .text._R*4core6ldebug* .text._R*4core7lparser* .text._R*4core4llex*) }
} INSERT AFTER .text;
