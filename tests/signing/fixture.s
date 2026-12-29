    .text
    .arm
    .align 2
    .global fixture_entry
    .global WinceSigningMarker

@ BOOL WINAPI DllMain(HINSTANCE, DWORD, LPVOID).
@ No stack, imports, memory accesses, or callee-saved register use.
fixture_entry:
    mov r0, #1
    bx lr

WinceSigningMarker:
    ldr r0, marker_address
    ldr r0, [r0]
    bx lr

    .align 2
marker_address:
    .word marker

    .align 2
marker:
    .word 0x57435347
