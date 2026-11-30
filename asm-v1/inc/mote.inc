; Mote: shared macros, constants and record layout (x64, MASM)

; ---- function frame ----------------------------------------------------
; Every function saves all non-volatile registers and reserves:
;   [rsp+00h .. 5Fh]  outgoing arguments (shadow space + up to 8 stack args)
;   [rsp+60h ..    ]  locals (LOC)
; "locals" must be a multiple of 16 and below 4000.
LOC EQU 60h

FUNC MACRO fn_, locals
fn_ PROC FRAME
    push rbp
    .pushreg rbp
    push rbx
    .pushreg rbx
    push rsi
    .pushreg rsi
    push rdi
    .pushreg rdi
    push r12
    .pushreg r12
    push r13
    .pushreg r13
    push r14
    .pushreg r14
    push r15
    .pushreg r15
    sub rsp, 68h + locals
    .allocstack 68h + locals
    .endprolog
ENDM

RETF_ MACRO locals
    add rsp, 68h + locals
    pop r15
    pop r14
    pop r13
    pop r12
    pop rdi
    pop rsi
    pop rbx
    pop rbp
    ret
ENDM

; UTF-16 string. Plain characters only (no < > ! & % ; or quotes).
WSTR MACRO lbl_, txt
lbl_ LABEL WORD
    FORC ch_, <txt>
        dw "&ch_"
    ENDM
    dw 0
ENDM

; ---- process record ----------------------------------------------------
MAXPROC     EQU 2048

R_PID       EQU 0       ; dd
R_PPID      EQU 4       ; dd
R_CREATE    EQU 8       ; dq
R_CPUTIME   EQU 16      ; dq
R_IOBYTES   EQU 24      ; dq
R_MEM       EQU 32      ; dq  private working set, bytes
R_IORATE    EQU 40      ; dq  bytes per second
R_CPU       EQU 48      ; dd  tenths of a percent
R_THREADS   EQU 52      ; dd
R_HANDLES   EQU 56      ; dd
R_GROUP     EQU 60      ; dd  GRP_*
R_SUSP      EQU 64      ; dd
R_SESSION   EQU 68      ; dd
R_NAME      EQU 72      ; 64 wchars
R_USER      EQU 200     ; 48 wchars
RECSIZE     EQU 296
NAMECHARS   EQU 64
USERCHARS   EQU 48

GRP_APP     EQU 0
GRP_BACK    EQU 1
GRP_SYSTEM  EQU 2

; column fields
F_NAME      EQU 0
F_PID       EQU 1
F_STATUS    EQU 2
F_USER      EQU 3
F_CPU       EQU 4
F_MEM       EQU 5
F_IO        EQU 6
F_THREADS   EQU 7
F_HANDLES   EQU 8

TAB_PROCESSES EQU 0
TAB_DETAILS   EQU 1

; ---- command ids -------------------------------------------------------
ID_TAB_PROC     EQU 101
ID_TAB_DET      EQU 102
ID_RUN          EQU 103
ID_END          EQU 104
ID_OPTIONS      EQU 105
ID_LIST         EQU 200

CMD_END         EQU 300
CMD_TREE        EQU 301
CMD_LOCATION    EQU 302
CMD_SEARCH      EQU 303
CMD_PROPS       EQU 304
CMD_GODETAILS   EQU 305
CMD_SUSPEND     EQU 306
CMD_RESUME      EQU 307
CMD_PRIO_FIRST  EQU 310
CMD_PRIO_LAST   EQU 315
CMD_SPEED_HIGH  EQU 320
CMD_SPEED_NORM  EQU 321
CMD_SPEED_LOW   EQU 322
CMD_SPEED_PAUSE EQU 323
CMD_REFRESH     EQU 324
CMD_ONTOP       EQU 330
CMD_DARK        EQU 331
CMD_ADMIN       EQU 332

; ---- Win32 messages used in more than one file -------------------------
LVM_GETNEXTITEM     EQU 100Ch
LVM_GETHEADER       EQU 101Fh
LVM_SETBKCOLOR      EQU 1001h
LVM_SETTEXTCOLOR    EQU 1024h
LVM_SETTEXTBKCOLOR  EQU 1026h
WM_NOTIFY           EQU 004Eh
