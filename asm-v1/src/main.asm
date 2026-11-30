; Mote: a small task manager. Window, layout, list and commands.
option casemap:none
include mote.inc

EXTERN GetModuleHandleW:PROC
EXTERN GetModuleFileNameW:PROC
EXTERN ExitProcess:PROC
EXTERN GetProcAddress:PROC
EXTERN lstrcpynW:PROC
EXTERN MulDiv:PROC
EXTERN LoadCursorW:PROC
EXTERN LoadIconW:PROC
EXTERN RegisterClassExW:PROC
EXTERN CreateWindowExW:PROC
EXTERN DefWindowProcW:PROC
EXTERN DestroyWindow:PROC
EXTERN ShowWindow:PROC
EXTERN GetMessageW:PROC
EXTERN TranslateMessage:PROC
EXTERN DispatchMessageW:PROC
EXTERN IsDialogMessageW:PROC
EXTERN PostQuitMessage:PROC
EXTERN SendMessageW:PROC
EXTERN SetTimer:PROC
EXTERN KillTimer:PROC
EXTERN MoveWindow:PROC
EXTERN GetClientRect:PROC
EXTERN GetDpiForWindow:PROC
EXTERN InvalidateRect:PROC
EXTERN BeginPaint:PROC
EXTERN EndPaint:PROC
EXTERN FillRect:PROC
EXTERN DrawTextW:PROC
EXTERN SetTextColor:PROC
EXTERN SetBkMode:PROC
EXTERN SelectObject:PROC
EXTERN CreateFontW:PROC
EXTERN DeleteObject:PROC
EXTERN wsprintfW:PROC
EXTERN CreatePopupMenu:PROC
EXTERN AppendMenuW:PROC
EXTERN TrackPopupMenu:PROC
EXTERN DestroyMenu:PROC
EXTERN GetCursorPos:PROC
EXTERN GetWindowRect:PROC
EXTERN SetWindowPos:PROC
EXTERN SetForegroundWindow:PROC
EXTERN SetFocus:PROC
EXTERN ShellExecuteW:PROC
EXTERN LoadLibraryW:PROC
EXTERN InitCommonControlsEx:PROC
EXTERN SetWindowSubclass:PROC

EXTERN Refresh:PROC
EXTERN BuildView:PROC
EXTERN RecPtr:PROC
EXTERN SetTarget:PROC
EXTERN EndTarget:PROC
EXTERN EndTree:PROC
EXTERN SuspendTarget:PROC
EXTERN ResumeTarget:PROC
EXTERN PriorityTarget:PROC
EXTERN OpenLocation:PROC
EXTERN ShowProps:PROC
EXTERN SearchOnline:PROC
EXTERN EnableDebugPrivilege:PROC
EXTERN DetectDark:PROC
EXTERN ApplyTheme:PROC
EXTERN DrawButton:PROC
EXTERN ListSubclass:PROC

EXTERN curCount:DWORD
EXTERN viewRows:DWORD
EXTERN viewCount:DWORD
EXTERN groupCount:DWORD
EXTERN sortField:DWORD
EXTERN sortDesc:DWORD
EXTERN curTab:DWORD
EXTERN cpuTotal:DWORD
EXTERN memLoad:DWORD
EXTERN isDark:DWORD
EXTERN clrText:DWORD
EXTERN clrAccent:DWORD
EXTERN brPanel:QWORD

PUBLIC Start
PUBLIC hMain
PUBLIC hList
PUBLIC hFont

LVM_SETITEMCOUNT    EQU 102Fh
LVM_INSERTCOLUMNW   EQU 1061h
LVM_DELETECOLUMN    EQU 101Ch
LVM_SETITEMSTATE    EQU 102Bh
LVM_ENSUREVISIBLE   EQU 1013h
LVM_SETEXTSTYLE     EQU 1036h
HDM_GETITEMW        EQU 120Bh
HDM_SETITEMW        EQU 120Ch

COLSPEC STRUCT
    cField  dd ?
    cWidth  dd ?        ; at 96 DPI
    cAlign  dd ?        ; 0 left, 1 right
    cPad    dd ?
    cTitle  dq ?
COLSPEC ENDS

.data
WSTR sClass, <MoteWindow>
WSTR sApp, <Mote>
WSTR sButton, <BUTTON>
WSTR sListClass, <SysListView32>
WSTR sFont, <Segoe UI>
WSTR sShell32, <shell32.dll>
WSTR sRunas, <runas>
WSTR sEmpty, < >

WSTR sTabProc, <Processes>
WSTR sTabDet, <Details>
WSTR sRun, <Run new task>
WSTR sEnd, <End task>
WSTR sOptions, <Options>

WSTR hName, <Name>
WSTR hPid, <PID>
WSTR hStatus, <Status>
WSTR hUser, <User name>
WSTR hCpu, <CPU>
WSTR hMem, <Memory>
WSTR hIo, <I/O>
WSTR hThreads, <Threads>
WSTR hHandles, <Handles>

WSTR sRunning, <Running>
WSTR sSuspended, <Suspended>

WSTR mTree, <End process tree>
WSTR mSuspend, <Suspend>
WSTR mResume, <Resume>
WSTR mPriority, <Set priority>
WSTR mLocation, <Open file location>
WSTR mSearch, <Search online>
WSTR mProps, <Properties>
WSTR mGoDet, <Go to details>
WSTR pRealtime, <Realtime>
WSTR pHigh, <High>
WSTR pAbove, <Above normal>
WSTR pNormal, <Normal>
WSTR pBelow, <Below normal>
WSTR pLow, <Low>
WSTR mSpeedHigh, <Update speed: High>
WSTR mSpeedNorm, <Update speed: Normal>
WSTR mSpeedLow, <Update speed: Low>
WSTR mSpeedPause, <Update speed: Paused>
mRefresh    dw 'R','e','f','r','e','s','h',' ','n','o','w',9,'F','5',0
WSTR mOnTop, <Always on top>
WSTR mDark, <Dark mode>
WSTR mAdmin, <Restart as administrator>

fUint       dw '%','u',0
fPercent    dw '%','u','.','%','u','%','%',0
fMemory     dw '%','u','.','%','u',' ','M','B',0
fRate       dw '%','u','.','%','u',' ','M','B','/','s',0
fGroupApp   dw 'A','p','p','s',' ','(','%','u',')',0
fGroupBack  dw 'B','a','c','k','g','r','o','u','n','d',' ','p','r','o','c','e','s','s','e','s',' ','(','%','u',')',0
fGroupSys   dw 'S','y','s','t','e','m',' ','p','r','o','c','e','s','s','e','s',' ','(','%','u',')',0
fStatus     dw 'P','r','o','c','e','s','s','e','s',':',' ','%','u',' ',' ',' ',' ',' ','C','P','U',':',' ','%','u','%','%'
            dw ' ',' ',' ',' ',' ','M','e','m','o','r','y',':',' ','%','u','%','%',0

ALIGN 8
colsProc    COLSPEC <F_NAME,  300, 0, 0, hName>
            COLSPEC <F_STATUS, 90, 0, 0, hStatus>
            COLSPEC <F_CPU,    80, 1, 0, hCpu>
            COLSPEC <F_MEM,   110, 1, 0, hMem>
            COLSPEC <F_IO,    100, 1, 0, hIo>
            COLSPEC <F_PID,    70, 1, 0, hPid>
NPROCCOLS   EQU 6
colsDet     COLSPEC <F_NAME,  220, 0, 0, hName>
            COLSPEC <F_PID,    65, 1, 0, hPid>
            COLSPEC <F_STATUS, 85, 0, 0, hStatus>
            COLSPEC <F_USER,  130, 0, 0, hUser>
            COLSPEC <F_CPU,    65, 1, 0, hCpu>
            COLSPEC <F_MEM,    95, 1, 0, hMem>
            COLSPEC <F_THREADS,65, 1, 0, hThreads>
            COLSPEC <F_HANDLES,70, 1, 0, hHandles>
NDETCOLS    EQU 8

btnIds      dd ID_TAB_PROC, ID_TAB_DET, ID_RUN, ID_END, ID_OPTIONS
btnWidth    dd 100, 90, 120, 90, 90
ALIGN 8
btnText     dq sTabProc, sTabDet, sRun, sEnd, sOptions
prioText    dq pRealtime, pHigh, pAbove, pNormal, pBelow, pLow
timerMs     dd 1000
alwaysTop   dd 0
dpi         dd 96

.data?
hInst       dq ?
hMain       dq ?
hList       dq ?
hFont       dq ?
hBtns       dq 5 dup(?)
selCreate   dq ?
selPid      dd ?
colCount    dd ?
statusText  dw 128 dup(?)
exePath     dw 1024 dup(?)

.code

; ecx = value at 96 DPI -> eax = scaled
FUNC Scale, 16
    mov edx, dpi
    mov r8d, 96
    call MulDiv
    RETF_ 16
Scale ENDP

; -> rax = column table for the current tab, ecx = column count
Columns PROC
    lea rax, colsProc
    mov ecx, NPROCCOLS
    cmp curTab, TAB_PROCESSES
    je @F
    lea rax, colsDet
    mov ecx, NDETCOLS
@@:
    ret
Columns ENDP

; ---- selection ---------------------------------------------------------
; -> rax = selected record, or 0 (nothing, or a group header)
FUNC Selected, 16
    mov rcx, hList
    mov edx, LVM_GETNEXTITEM
    mov r8, -1
    mov r9d, 2                      ; LVNI_SELECTED
    call SendMessageW
    cmp eax, 0
    jl se_none
    cmp eax, viewCount
    jge se_none
    lea rcx, viewRows
    mov ecx, [rcx+rax*4]
    test ecx, ecx
    js se_none
    call RecPtr
    jmp se_out
se_none:
    xor eax, eax
se_out:
    RETF_ 16
Selected ENDP

FUNC RememberSelection, 16
    mov selPid, -1
    call Selected
    test rax, rax
    jz rs_out
    mov ecx, [rax+R_PID]
    mov selPid, ecx
    mov rcx, [rax+R_CREATE]
    mov selCreate, rcx
rs_out:
    RETF_ 16
RememberSelection ENDP

; ecx = row (-1 = all), edx = state, r8d = mask
FUNC SetRowState, 96
    mov ebx, ecx
    mov [rsp+LOC+12], edx           ; LVITEMW.state
    mov [rsp+LOC+16], r8d           ; LVITEMW.stateMask
    mov rcx, hList
    mov edx, LVM_SETITEMSTATE
    movsxd r8, ebx
    lea r9, [rsp+LOC]
    call SendMessageW
    RETF_ 96
SetRowState ENDP

; Rows move on every refresh, so reselect by process rather than by position
FUNC RestoreSelection, 16
    mov ecx, -1
    xor edx, edx
    mov r8d, 3
    call SetRowState
    cmp selPid, -1
    je re_out
    xor r12d, r12d
re_loop:
    cmp r12d, viewCount
    jae re_out
    lea rax, viewRows
    mov ecx, [rax+r12*4]
    test ecx, ecx
    js re_next
    call RecPtr
    mov ecx, [rax+R_PID]
    cmp ecx, selPid
    jne re_next
    mov rcx, [rax+R_CREATE]
    cmp rcx, selCreate
    jne re_next
    mov ecx, r12d
    mov edx, 3                      ; focused | selected
    mov r8d, 3
    call SetRowState
    jmp re_out
re_next:
    inc r12d
    jmp re_loop
re_out:
    RETF_ 16
RestoreSelection ENDP

; Re-sort and redraw without taking a new snapshot (selection already remembered)
FUNC Present, 16
    call BuildView
    mov rcx, hList
    mov edx, LVM_SETITEMCOUNT
    mov r8d, viewCount
    mov r9d, 3                      ; NOINVALIDATEALL | NOSCROLL
    call SendMessageW
    call RestoreSelection
    mov rcx, hList
    xor edx, edx
    xor r8d, r8d
    call InvalidateRect
    RETF_ 16
Present ENDP

FUNC Update, 16
    call RememberSelection
    call Refresh
    call Present
    lea rcx, statusText
    lea rdx, fStatus
    mov r8d, curCount
    mov r9d, cpuTotal
    mov eax, memLoad
    mov [rsp+20h], rax
    call wsprintfW
    mov rcx, hMain
    xor edx, edx
    xor r8d, r8d
    call InvalidateRect
    RETF_ 16
Update ENDP

; ---- columns -----------------------------------------------------------
FUNC SortArrow, 96
    mov rcx, hList
    mov edx, LVM_GETHEADER
    xor r8d, r8d
    xor r9d, r9d
    call SendMessageW
    mov rbx, rax
    xor r12d, r12d
sa_loop:
    call Columns
    cmp r12d, ecx
    jae sa_out
    mov edx, r12d
    imul rdx, rdx, SIZEOF COLSPEC
    mov r13d, [rax+rdx]             ; field of this column
    mov dword ptr [rsp+LOC], 4      ; HDI_FORMAT
    mov rcx, rbx
    mov edx, HDM_GETITEMW
    mov r8d, r12d
    lea r9, [rsp+LOC]
    call SendMessageW
    and dword ptr [rsp+LOC+28], NOT 600h
    cmp r13d, sortField
    jne sa_set
    mov eax, 400h                   ; HDF_SORTUP
    cmp sortDesc, 0
    je sa_arrow
    mov eax, 200h                   ; HDF_SORTDOWN
sa_arrow:
    or [rsp+LOC+28], eax
sa_set:
    mov rcx, rbx
    mov edx, HDM_SETITEMW
    mov r8d, r12d
    lea r9, [rsp+LOC]
    call SendMessageW
    inc r12d
    jmp sa_loop
sa_out:
    RETF_ 96
SortArrow ENDP

FUNC SetColumns, 64
sc_delete:
    mov rcx, hList
    mov edx, LVM_DELETECOLUMN
    xor r8d, r8d
    xor r9d, r9d
    call SendMessageW
    test rax, rax
    jnz sc_delete
    call Columns
    mov rsi, rax
    mov colCount, ecx
    xor r12d, r12d
sc_add:
    cmp r12d, colCount
    jae sc_done
    mov dword ptr [rsp+LOC], 0Fh    ; FMT | WIDTH | TEXT | SUBITEM
    mov eax, [rsi].COLSPEC.cAlign
    mov [rsp+LOC+4], eax
    mov ecx, [rsi].COLSPEC.cWidth
    call Scale
    mov [rsp+LOC+8], eax
    mov rax, [rsi].COLSPEC.cTitle
    mov [rsp+LOC+16], rax
    mov [rsp+LOC+28], r12d
    mov rcx, hList
    mov edx, LVM_INSERTCOLUMNW
    mov r8d, r12d
    lea r9, [rsp+LOC]
    call SendMessageW
    add rsi, SIZEOF COLSPEC
    inc r12d
    jmp sc_add
sc_done:
    call SortArrow
    RETF_ 64
SetColumns ENDP

; ecx = tab
FUNC SwitchTab, 16
    cmp ecx, curTab
    je st_out
    mov ebx, ecx
    call RememberSelection
    mov curTab, ebx
    mov sortField, F_NAME
    mov sortDesc, 0
    call SetColumns
    call Present
    mov rcx, hList
    mov edx, LVM_GETNEXTITEM
    mov r8, -1
    mov r9d, 2
    call SendMessageW
    cmp eax, 0
    jl st_buttons
    mov rcx, hList
    mov edx, LVM_ENSUREVISIBLE
    movsxd r8, eax
    xor r9d, r9d
    call SendMessageW
st_buttons:
    mov rcx, hBtns
    xor edx, edx
    mov r8d, 1
    call InvalidateRect
    mov rcx, hBtns+8
    xor edx, edx
    mov r8d, 1
    call InvalidateRect
st_out:
    RETF_ 16
SwitchTab ENDP

; ---- cell text ---------------------------------------------------------
; rcx = destination, rdx = format, r8 = value in tenths
FUNC Tenths, 16
    mov rbx, rcx
    mov rsi, rdx
    mov rax, r8
    xor edx, edx
    mov ecx, 10
    div rcx
    mov r9d, edx
    mov r8d, eax
    mov rcx, rbx
    mov rdx, rsi
    call wsprintfW
    RETF_ 16
Tenths ENDP

; rcx = NMLVDISPINFOW
FUNC FillCell, 16
    mov rsi, rcx
    test dword ptr [rsi+24], 1      ; LVIF_TEXT
    jz fc_out
    mov rdi, [rsi+48]               ; destination
    cmp dword ptr [rsi+56], 64      ; cchTextMax
    jl fc_out
    mov word ptr [rdi], 0
    mov eax, [rsi+28]               ; row
    cmp eax, viewCount
    jae fc_out
    lea rcx, viewRows
    mov r12d, [rcx+rax*4]
    mov r13d, [rsi+32]              ; column
    cmp r13d, colCount
    jae fc_out
    call Columns
    mov edx, r13d
    imul rdx, rdx, SIZEOF COLSPEC
    mov r14d, [rax+rdx]             ; field

    test r12d, r12d
    jns fc_record
    test r13d, r13d                 ; group header: first column only
    jnz fc_out
    mov eax, -1
    sub eax, r12d                   ; group number
    lea rcx, groupCount
    mov r8d, [rcx+rax*4]
    lea rdx, fGroupApp
    test eax, eax
    jz fc_group
    lea rdx, fGroupBack
    cmp eax, GRP_BACK
    je fc_group
    lea rdx, fGroupSys
fc_group:
    mov rcx, rdi
    call wsprintfW
    jmp fc_out

fc_record:
    mov ecx, r12d
    call RecPtr
    mov rbx, rax
    cmp r14d, F_NAME
    je fc_name
    cmp r14d, F_USER
    je fc_user
    cmp r14d, F_STATUS
    je fc_status
    cmp r14d, F_CPU
    je fc_cpu
    cmp r14d, F_MEM
    je fc_mem
    cmp r14d, F_IO
    je fc_io
    mov r8d, [rbx+R_PID]
    cmp r14d, F_PID
    je fc_uint
    mov r8d, [rbx+R_THREADS]
    cmp r14d, F_THREADS
    je fc_uint
    mov r8d, [rbx+R_HANDLES]
fc_uint:
    mov rcx, rdi
    lea rdx, fUint
    call wsprintfW
    jmp fc_out
fc_name:
    lea rdx, [rbx+R_NAME]
    jmp fc_copy
fc_user:
    lea rdx, [rbx+R_USER]
    jmp fc_copy
fc_status:
    lea rdx, sRunning
    cmp dword ptr [rbx+R_SUSP], 0
    je fc_copy
    lea rdx, sSuspended
fc_copy:
    mov rcx, rdi
    mov r8d, [rsi+56]
    call lstrcpynW
    jmp fc_out
fc_cpu:
    mov r8d, [rbx+R_CPU]
    mov rcx, rdi
    lea rdx, fPercent
    call Tenths
    jmp fc_out
fc_mem:
    mov rax, [rbx+R_MEM]
    lea r15, fMemory
    jmp fc_mb
fc_io:
    mov rax, [rbx+R_IORATE]
    lea r15, fRate
fc_mb:                              ; bytes -> tenths of a MiB
    imul rax, rax, 10
    shr rax, 20
    mov r8, rax
    mov rcx, rdi
    mov rdx, r15
    call Tenths
fc_out:
    RETF_ 16
FillCell ENDP

; ---- menus -------------------------------------------------------------
; rcx = menu, edx = id, r8 = text, r9d = checked
FUNC AddItem, 16
    mov eax, edx
    xor edx, edx                    ; MF_STRING
    test r9d, r9d
    jz ai_go
    mov edx, 8                      ; MF_CHECKED
ai_go:
    mov r9, r8
    mov r8d, eax
    call AppendMenuW
    RETF_ 16
AddItem ENDP

ITEM MACRO id, text, check:=<0>
    mov rcx, rbx
    mov edx, id
    lea r8, text
    mov r9d, check
    call AddItem
ENDM

SEPARATOR MACRO
    mov rcx, rbx
    mov edx, 800h                   ; MF_SEPARATOR
    xor r8d, r8d
    xor r9d, r9d
    call AppendMenuW
ENDM

; rcx = menu, edx = x, r8d = y -> runs the menu, eax = chosen id or 0
FUNC RunMenu, 16
    mov rbx, rcx
    mov esi, edx
    mov edi, r8d
    mov rcx, hMain
    call SetForegroundWindow
    mov rcx, rbx
    mov edx, 102h                   ; RETURNCMD | RIGHTBUTTON
    mov r8d, esi
    mov r9d, edi
    mov qword ptr [rsp+20h], 0
    mov rax, hMain
    mov [rsp+28h], rax
    mov qword ptr [rsp+30h], 0
    call TrackPopupMenu
    mov esi, eax
    mov rcx, rbx
    call DestroyMenu
    mov eax, esi
    RETF_ 16
RunMenu ENDP

FUNC OptionsMenu, 32
    call CreatePopupMenu
    mov rbx, rax
    xor r12d, r12d
    cmp timerMs, 500
    sete r12b
    ITEM CMD_SPEED_HIGH, mSpeedHigh, r12d
    xor r12d, r12d
    cmp timerMs, 1000
    sete r12b
    ITEM CMD_SPEED_NORM, mSpeedNorm, r12d
    xor r12d, r12d
    cmp timerMs, 4000
    sete r12b
    ITEM CMD_SPEED_LOW, mSpeedLow, r12d
    xor r12d, r12d
    cmp timerMs, 0
    sete r12b
    ITEM CMD_SPEED_PAUSE, mSpeedPause, r12d
    ITEM CMD_REFRESH, mRefresh
    SEPARATOR
    ITEM CMD_ONTOP, mOnTop, alwaysTop
    ITEM CMD_DARK, mDark, isDark
    SEPARATOR
    ITEM CMD_ADMIN, mAdmin
    mov rcx, hBtns+32               ; drop down from the Options button
    lea rdx, [rsp+LOC]
    call GetWindowRect
    mov rcx, rbx
    mov edx, [rsp+LOC]
    mov r8d, [rsp+LOC+12]
    call RunMenu
    test eax, eax
    jz om_out
    mov ecx, eax
    call Command
om_out:
    RETF_ 32
OptionsMenu ENDP

; ecx = x, edx = y (screen), -1 -1 when opened from the keyboard
FUNC ProcessMenu, 32
    mov r12d, ecx
    mov r13d, edx
    call Selected
    test rax, rax
    jz pm_out
    mov rcx, rax
    call SetTarget
    cmp r12d, -1
    jne pm_build
    lea rcx, [rsp+LOC]
    call GetCursorPos
    mov r12d, [rsp+LOC]
    mov r13d, [rsp+LOC+4]
pm_build:
    call CreatePopupMenu
    mov r14, rax                    ; priority submenu
    mov rbx, rax
    xor r15d, r15d
pm_prio:
    mov rcx, rbx
    lea edx, [r15+CMD_PRIO_FIRST]
    lea rax, prioText
    mov r8, [rax+r15*8]
    xor r9d, r9d
    call AddItem
    inc r15d
    cmp r15d, 6
    jb pm_prio

    call CreatePopupMenu
    mov rbx, rax
    ITEM CMD_END, sEnd
    ITEM CMD_TREE, mTree
    SEPARATOR
    ITEM CMD_SUSPEND, mSuspend
    ITEM CMD_RESUME, mResume
    mov rcx, rbx
    mov edx, 10h                    ; MF_POPUP
    mov r8, r14
    lea r9, mPriority
    call AppendMenuW
    SEPARATOR
    ITEM CMD_LOCATION, mLocation
    ITEM CMD_SEARCH, mSearch
    ITEM CMD_PROPS, mProps
    cmp curTab, TAB_PROCESSES
    jne pm_run
    SEPARATOR
    ITEM CMD_GODETAILS, mGoDet
pm_run:
    mov rcx, rbx
    mov edx, r12d
    mov r8d, r13d
    call RunMenu
    test eax, eax
    jz pm_out
    mov ecx, eax
    call Command
pm_out:
    RETF_ 32
ProcessMenu ENDP

; ---- commands ----------------------------------------------------------
; ecx = timer interval in ms, 0 = paused
FUNC SetSpeed, 16
    mov timerMs, ecx
    mov rcx, hMain
    mov edx, 1
    call KillTimer
    cmp timerMs, 0
    je ss_out
    mov rcx, hMain
    mov edx, 1
    mov r8d, timerMs
    xor r9d, r9d
    call SetTimer
ss_out:
    RETF_ 16
SetSpeed ENDP

FUNC RunDialog, 16
    lea rcx, sShell32
    call LoadLibraryW
    mov rcx, rax
    mov edx, 61                     ; RunFileDlg: the Windows "Run" box
    call GetProcAddress
    test rax, rax
    jz rd_out
    mov rbx, rax
    mov rcx, hMain
    xor edx, edx
    xor r8d, r8d
    xor r9d, r9d
    mov qword ptr [rsp+20h], 0
    mov qword ptr [rsp+28h], 0
    call rbx
rd_out:
    RETF_ 16
RunDialog ENDP

FUNC RestartElevated, 16
    xor ecx, ecx
    lea rdx, exePath
    mov r8d, 1024
    call GetModuleFileNameW
    mov rcx, hMain
    lea rdx, sRunas
    lea r8, exePath
    xor r9d, r9d
    mov qword ptr [rsp+20h], 0
    mov dword ptr [rsp+28h], 1
    call ShellExecuteW
    cmp rax, 32
    jbe rv_out                      ; cancelled at the UAC prompt
    mov rcx, hMain
    call DestroyWindow
rv_out:
    RETF_ 16
RestartElevated ENDP

; ecx = command id
FUNC Command, 16
    mov ebx, ecx
    cmp ebx, ID_TAB_PROC
    je co_tabProc
    cmp ebx, ID_TAB_DET
    je co_tabDet
    cmp ebx, ID_RUN
    je co_run
    cmp ebx, ID_OPTIONS
    je co_options
    cmp ebx, ID_END
    je co_endSelected
    cmp ebx, CMD_END
    je co_end
    cmp ebx, CMD_TREE
    je co_tree
    cmp ebx, CMD_SUSPEND
    je co_suspend
    cmp ebx, CMD_RESUME
    je co_resume
    cmp ebx, CMD_LOCATION
    je co_location
    cmp ebx, CMD_SEARCH
    je co_search
    cmp ebx, CMD_PROPS
    je co_props
    cmp ebx, CMD_GODETAILS
    je co_tabDet
    cmp ebx, CMD_PRIO_FIRST
    jb co_out
    cmp ebx, CMD_PRIO_LAST
    jbe co_prio
    mov ecx, 500
    cmp ebx, CMD_SPEED_HIGH
    je co_speed
    mov ecx, 1000
    cmp ebx, CMD_SPEED_NORM
    je co_speed
    mov ecx, 4000
    cmp ebx, CMD_SPEED_LOW
    je co_speed
    xor ecx, ecx
    cmp ebx, CMD_SPEED_PAUSE
    je co_speed
    cmp ebx, CMD_REFRESH
    je co_refresh
    cmp ebx, CMD_ONTOP
    je co_ontop
    cmp ebx, CMD_DARK
    je co_dark
    cmp ebx, CMD_ADMIN
    je co_admin
    jmp co_out
co_tabProc:
    mov ecx, TAB_PROCESSES
    call SwitchTab
    jmp co_focus
co_tabDet:
    mov ecx, TAB_DETAILS
    call SwitchTab
    jmp co_focus
co_run:
    call RunDialog
    jmp co_refresh
co_options:
    call OptionsMenu
    jmp co_focus
co_endSelected:
    call Selected
    test rax, rax
    jz co_focus
    mov rcx, rax
    call SetTarget
co_end:
    call EndTarget
    jmp co_refresh
co_tree:
    call EndTree
    jmp co_refresh
co_suspend:
    call SuspendTarget
    jmp co_refresh
co_resume:
    call ResumeTarget
    jmp co_refresh
co_location:
    call OpenLocation
    jmp co_out
co_search:
    call SearchOnline
    jmp co_out
co_props:
    call ShowProps
    jmp co_out
co_prio:
    lea ecx, [rbx-CMD_PRIO_FIRST]
    call PriorityTarget
    jmp co_out
co_speed:
    call SetSpeed
    jmp co_out
co_refresh:
    call Update
co_focus:
    mov rcx, hList
    call SetFocus
    jmp co_out
co_ontop:
    xor alwaysTop, 1
    mov rcx, hMain
    mov rdx, -2                     ; HWND_NOTOPMOST
    cmp alwaysTop, 0
    je co_pos
    mov rdx, -1                     ; HWND_TOPMOST
co_pos:
    xor r8d, r8d
    xor r9d, r9d
    mov qword ptr [rsp+20h], 0
    mov dword ptr [rsp+28h], 3      ; NOSIZE | NOMOVE
    call SetWindowPos
    jmp co_out
co_dark:
    xor isDark, 1
    call ApplyTheme
    jmp co_out
co_admin:
    call RestartElevated
co_out:
    RETF_ 16
Command ENDP

; ---- window ------------------------------------------------------------
FUNC MakeFont, 16
    mov rcx, hFont
    call DeleteObject
    mov ecx, 9
    mov edx, dpi
    mov r8d, 72
    call MulDiv
    neg eax
    mov ecx, eax                    ; height
    xor edx, edx
    xor r8d, r8d
    xor r9d, r9d
    mov qword ptr [rsp+20h], 400    ; weight
    mov qword ptr [rsp+28h], 0
    mov qword ptr [rsp+30h], 0
    mov qword ptr [rsp+38h], 0
    mov qword ptr [rsp+40h], 1      ; DEFAULT_CHARSET
    mov qword ptr [rsp+48h], 0
    mov qword ptr [rsp+50h], 0
    mov qword ptr [rsp+58h], 5      ; CLEARTYPE_QUALITY
    lea rax, sFont
    ; CreateFontW takes 14 arguments: the last two go in the local area
    mov [rsp+68h], rax
    mov qword ptr [rsp+60h], 0      ; pitch and family
    call CreateFontW
    mov hFont, rax
    mov rcx, hList
    mov edx, 30h                    ; WM_SETFONT
    mov r8, rax
    mov r9d, 1
    call SendMessageW
    RETF_ 16
MakeFont ENDP

FUNC Layout, 48
    mov rcx, hMain
    lea rdx, [rsp+LOC]
    call GetClientRect
    mov ecx, 36
    call Scale
    mov r12d, eax                   ; toolbar height
    mov ecx, 26
    call Scale
    mov r13d, eax                   ; status height
    xor r14d, r14d                  ; button index
    xor r15d, r15d                  ; x for the tabs
la_button:
    lea rax, btnWidth
    mov ecx, [rax+r14*4]
    call Scale
    mov edi, eax                    ; width
    cmp r14d, 2
    jae la_right
    mov edx, r15d
    add r15d, edi
    jmp la_move
la_right:                           ; Options sits furthest right
    mov edx, [rsp+LOC+8]
    mov ebx, 4
la_sum:
    lea rax, btnWidth
    mov ecx, [rax+rbx*4]
    mov [rsp+LOC+32], edx
    call Scale
    mov edx, [rsp+LOC+32]
    sub edx, eax
    cmp ebx, r14d
    je la_move
    dec ebx
    jmp la_sum
la_move:
    lea rax, hBtns
    mov rcx, [rax+r14*8]
    xor r8d, r8d
    mov r9d, edi
    mov [rsp+20h], r12
    mov qword ptr [rsp+28h], 1
    call MoveWindow
    inc r14d
    cmp r14d, 5
    jb la_button

    mov rcx, hList
    xor edx, edx
    mov r8d, r12d
    mov r9d, [rsp+LOC+8]
    mov eax, [rsp+LOC+12]
    sub eax, r12d
    sub eax, r13d
    mov [rsp+20h], rax
    mov qword ptr [rsp+28h], 1
    call MoveWindow
    mov rcx, hMain
    xor edx, edx
    xor r8d, r8d
    call InvalidateRect
    RETF_ 48
Layout ENDP

; rcx = window
FUNC OnCreate, 32
    mov hMain, rcx
    call GetDpiForWindow
    mov dpi, eax

    xor r12d, r12d
oc_button:
    xor ecx, ecx
    lea rdx, sButton
    lea rax, btnText
    mov r8, [rax+r12*8]
    mov r9d, 5001000Bh              ; CHILD | VISIBLE | TABSTOP | BS_OWNERDRAW
    mov qword ptr [rsp+20h], 0
    mov qword ptr [rsp+28h], 0
    mov qword ptr [rsp+30h], 0
    mov qword ptr [rsp+38h], 0
    mov rax, hMain
    mov [rsp+40h], rax
    lea rax, btnIds
    mov eax, [rax+r12*4]
    mov [rsp+48h], rax
    mov rax, hInst
    mov [rsp+50h], rax
    mov qword ptr [rsp+58h], 0
    call CreateWindowExW
    lea rcx, hBtns
    mov [rcx+r12*8], rax
    inc r12d
    cmp r12d, 5
    jb oc_button

    xor ecx, ecx
    lea rdx, sListClass
    lea r8, sEmpty
    mov r9d, 5001100Dh              ; CHILD|VISIBLE|TABSTOP|OWNERDATA|SHOWSELALWAYS|SINGLESEL|REPORT
    mov qword ptr [rsp+20h], 0
    mov qword ptr [rsp+28h], 0
    mov qword ptr [rsp+30h], 0
    mov qword ptr [rsp+38h], 0
    mov rax, hMain
    mov [rsp+40h], rax
    mov qword ptr [rsp+48h], ID_LIST
    mov rax, hInst
    mov [rsp+50h], rax
    mov qword ptr [rsp+58h], 0
    call CreateWindowExW
    mov hList, rax

    mov rcx, rax
    mov edx, LVM_SETEXTSTYLE
    xor r8d, r8d
    mov r9d, 10020h                 ; DOUBLEBUFFER | FULLROWSELECT
    call SendMessageW
    mov rcx, hList
    lea rdx, ListSubclass
    mov r8d, 1
    xor r9d, r9d
    call SetWindowSubclass

    mov ecx, 900                    ; initial size, scaled for the monitor
    call Scale
    mov r12d, eax
    mov ecx, 640
    call Scale
    mov rcx, hMain
    xor edx, edx
    xor r8d, r8d
    xor r9d, r9d
    mov [rsp+20h], r12
    mov [rsp+28h], rax
    mov dword ptr [rsp+30h], 6      ; NOMOVE | NOZORDER
    call SetWindowPos
    call MakeFont
    call SetColumns
    call ApplyTheme
    call Layout
    call Update
    mov ecx, timerMs
    call SetSpeed
    RETF_ 32
OnCreate ENDP

FUNC Paint, 128
    mov rcx, hMain
    lea rdx, [rsp+LOC]              ; PAINTSTRUCT (72 bytes)
    call BeginPaint
    mov rbx, rax
    mov rcx, hMain
    lea rdx, [rsp+LOC+80]
    call GetClientRect
    mov rcx, rbx
    lea rdx, [rsp+LOC+80]
    mov r8, brPanel
    call FillRect
    mov ecx, 26
    call Scale
    mov ecx, [rsp+LOC+92]
    sub ecx, eax
    mov [rsp+LOC+84], ecx           ; status strip top
    mov ecx, 10
    call Scale
    mov [rsp+LOC+80], eax
    mov rcx, rbx
    mov edx, 1
    call SetBkMode
    mov rcx, rbx
    mov edx, clrText
    call SetTextColor
    mov rcx, rbx
    mov rdx, hFont
    call SelectObject
    mov rcx, rbx
    lea rdx, statusText
    mov r8d, -1
    lea r9, [rsp+LOC+80]
    mov dword ptr [rsp+20h], 24h    ; VCENTER | SINGLELINE
    call DrawTextW
    mov rcx, hMain
    lea rdx, [rsp+LOC]
    call EndPaint
    RETF_ 128
Paint ENDP

; rcx = NMHDR of a list notification -> rax = result
FUNC OnNotify, 16
    mov rsi, rcx
    mov rax, [rsi]
    cmp rax, hList
    jne no_zero
    mov eax, [rsi+16]               ; code
    cmp eax, -177                   ; LVN_GETDISPINFOW
    je no_text
    cmp eax, -108                   ; LVN_COLUMNCLICK
    je no_column
    cmp eax, -12                    ; NM_CUSTOMDRAW
    je no_draw
    jmp no_zero
no_text:
    mov rcx, rsi
    call FillCell
    jmp no_zero
no_column:
    mov ebx, [rsi+28]               ; column
    cmp ebx, colCount
    jae no_zero
    call Columns
    imul rbx, rbx, SIZEOF COLSPEC
    mov ebx, [rax+rbx]              ; field
    cmp ebx, sortField
    jne no_newField
    xor sortDesc, 1
    jmp no_resort
no_newField:
    mov sortField, ebx
    ; numbers start biggest first, text starts A to Z
    xor eax, eax
    cmp ebx, F_CPU
    jb no_setDir
    mov eax, 1
no_setDir:
    mov sortDesc, eax
no_resort:
    call RememberSelection
    call SortArrow
    call Present
    jmp no_zero
no_draw:
    mov eax, [rsi+24]               ; draw stage
    cmp eax, 1
    jne no_item
    mov eax, 20h                    ; CDRF_NOTIFYITEMDRAW
    jmp no_out
no_item:
    cmp eax, 10001h
    jne no_zero
    mov rax, [rsi+56]               ; row
    cmp eax, viewCount
    jae no_zero
    lea rcx, viewRows
    cmp dword ptr [rcx+rax*4], 0
    jge no_zero
    mov eax, clrAccent
    mov [rsi+80], eax               ; NMLVCUSTOMDRAW.clrText
    mov eax, 2                      ; CDRF_NEWFONT
    jmp no_out
no_zero:
    xor eax, eax
no_out:
    RETF_ 16
OnNotify ENDP

; rcx=hwnd, edx=msg, r8=wParam, r9=lParam
FUNC WndProc, 48
    mov rsi, rcx
    mov edi, edx
    mov r12, r8
    mov r13, r9
    cmp edi, 1                      ; WM_CREATE
    je wp_create
    cmp edi, 2                      ; WM_DESTROY
    je wp_destroy
    cmp edi, 5                      ; WM_SIZE
    je wp_size
    cmp edi, 0Fh                    ; WM_PAINT
    je wp_paint
    cmp edi, 14h                    ; WM_ERASEBKGND
    je wp_one
    cmp edi, 24h                    ; WM_GETMINMAXINFO
    je wp_minmax
    cmp edi, 2Bh                    ; WM_DRAWITEM
    je wp_drawitem
    cmp edi, WM_NOTIFY
    je wp_notify
    cmp edi, 7Bh                    ; WM_CONTEXTMENU
    je wp_context
    cmp edi, 111h                   ; WM_COMMAND
    je wp_command
    cmp edi, 113h                   ; WM_TIMER
    je wp_timer
    cmp edi, 2E0h                   ; WM_DPICHANGED
    je wp_dpi
wp_default:
    mov rcx, rsi
    mov edx, edi
    mov r8, r12
    mov r9, r13
    call DefWindowProcW
    jmp wp_out
wp_create:
    mov rcx, rsi
    call OnCreate
    jmp wp_zero
wp_destroy:
    xor ecx, ecx
    call PostQuitMessage
    jmp wp_zero
wp_size:
    cmp hList, 0
    je wp_zero
    cmp r12d, 1                     ; SIZE_MINIMIZED: stop all work
    jne wp_visible
    mov rcx, rsi
    mov edx, 1
    call KillTimer
    jmp wp_zero
wp_visible:
    call Layout
    mov ecx, timerMs
    call SetSpeed
    jmp wp_zero
wp_paint:
    call Paint
    jmp wp_zero
wp_minmax:
    mov ecx, 520
    call Scale
    mov [r13+24], eax               ; ptMinTrackSize.x
    mov ecx, 300
    call Scale
    mov [r13+28], eax
    jmp wp_zero
wp_drawitem:
    mov rcx, r13
    call DrawButton
    jmp wp_one
wp_notify:
    mov rcx, r13
    call OnNotify
    jmp wp_out
wp_context:
    cmp r12, hList
    jne wp_default
    movsx ecx, r13w                 ; x
    mov rdx, r13
    shr rdx, 16
    movsx edx, dx                   ; y
    call ProcessMenu
    jmp wp_zero
wp_command:
    movzx ecx, r12w
    call Command
    jmp wp_zero
wp_timer:
    call Update
    jmp wp_zero
wp_dpi:
    movzx eax, r12w
    mov dpi, eax
    mov rcx, rsi
    xor edx, edx
    mov r8d, [r13]
    mov r9d, [r13+4]
    mov eax, [r13+8]
    sub eax, r8d
    mov [rsp+20h], rax
    mov eax, [r13+12]
    sub eax, r9d
    mov [rsp+28h], rax
    mov dword ptr [rsp+30h], 14h    ; NOZORDER | NOACTIVATE
    call SetWindowPos
    call MakeFont
    call SetColumns
    call Layout
    jmp wp_zero
wp_one:
    mov eax, 1
    jmp wp_out
wp_zero:
    xor eax, eax
wp_out:
    RETF_ 48
WndProc ENDP

; ---- entry -------------------------------------------------------------
FUNC Start, 144
    mov dword ptr [rsp+LOC], 8      ; INITCOMMONCONTROLSEX
    mov dword ptr [rsp+LOC+4], 1    ; ICC_LISTVIEW_CLASSES
    lea rcx, [rsp+LOC]
    call InitCommonControlsEx
    xor ecx, ecx
    call GetModuleHandleW
    mov hInst, rax
    call EnableDebugPrivilege
    call DetectDark

    lea rdi, [rsp+LOC+16]           ; WNDCLASSEXW (80 bytes)
    xor eax, eax
    mov ecx, 10
    rep stosq
    mov dword ptr [rsp+LOC+16], 80
    lea rax, WndProc
    mov [rsp+LOC+24], rax
    mov rax, hInst
    mov [rsp+LOC+40], rax
    xor ecx, ecx
    mov edx, 32512                  ; IDI_APPLICATION
    call LoadIconW
    mov [rsp+LOC+48], rax
    xor ecx, ecx
    mov edx, 32512                  ; IDC_ARROW
    call LoadCursorW
    mov [rsp+LOC+56], rax
    lea rax, sClass
    mov [rsp+LOC+80], rax
    lea rcx, [rsp+LOC+16]
    call RegisterClassExW

    xor ecx, ecx
    lea rdx, sClass
    lea r8, sApp
    mov r9d, 02CF0000h              ; OVERLAPPEDWINDOW | CLIPCHILDREN
    mov eax, 80000000h              ; CW_USEDEFAULT
    mov [rsp+20h], rax
    mov [rsp+28h], rax
    mov qword ptr [rsp+30h], 900
    mov qword ptr [rsp+38h], 640
    mov qword ptr [rsp+40h], 0
    mov qword ptr [rsp+48h], 0
    mov rax, hInst
    mov [rsp+50h], rax
    mov qword ptr [rsp+58h], 0
    call CreateWindowExW
    test rax, rax
    jz sm_exit
    mov rcx, rax
    mov edx, 10                     ; SW_SHOWDEFAULT
    call ShowWindow
    mov rcx, hList
    call SetFocus

sm_loop:
    lea rcx, [rsp+LOC+96]           ; MSG (48 bytes)
    xor edx, edx
    xor r8d, r8d
    xor r9d, r9d
    call GetMessageW
    cmp eax, 0
    jle sm_exit
    cmp dword ptr [rsp+LOC+104], 100h   ; WM_KEYDOWN
    jne sm_dialog
    mov rax, [rsp+LOC+112]              ; wParam
    cmp eax, 2Eh                        ; VK_DELETE
    jne sm_f5
    mov ecx, ID_END
    call Command
    jmp sm_loop
sm_f5:
    cmp eax, 74h                        ; VK_F5
    jne sm_dialog
    mov ecx, CMD_REFRESH
    call Command
    jmp sm_loop
sm_dialog:
    mov rcx, hMain                      ; Tab key moves between controls
    lea rdx, [rsp+LOC+96]
    call IsDialogMessageW
    test eax, eax
    jnz sm_loop
    lea rcx, [rsp+LOC+96]
    call TranslateMessage
    lea rcx, [rsp+LOC+96]
    call DispatchMessageW
    jmp sm_loop
sm_exit:
    xor ecx, ecx
    call ExitProcess
Start ENDP

END
