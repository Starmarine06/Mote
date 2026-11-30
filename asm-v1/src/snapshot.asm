; Process collection, CPU/I-O deltas, grouping, sorting and the visible row list
option casemap:none
include mote.inc

EXTERN NtQuerySystemInformation:PROC
EXTERN VirtualAlloc:PROC
EXTERN VirtualFree:PROC
EXTERN GetSystemTimes:PROC
EXTERN GetTickCount64:PROC
EXTERN GlobalMemoryStatusEx:PROC
EXTERN OpenProcess:PROC
EXTERN OpenProcessToken:PROC
EXTERN GetTokenInformation:PROC
EXTERN LookupAccountSidW:PROC
EXTERN CloseHandle:PROC
EXTERN lstrcpynW:PROC
EXTERN lstrcmpiW:PROC
EXTERN EnumWindows:PROC
EXTERN IsWindowVisible:PROC
EXTERN GetWindow:PROC
EXTERN GetWindowLongW:PROC
EXTERN GetWindowTextLengthW:PROC
EXTERN GetShellWindow:PROC
EXTERN GetWindowThreadProcessId:PROC
EXTERN DwmGetWindowAttribute:PROC

PUBLIC Refresh
PUBLIC BuildView
PUBLIC RecPtr
PUBLIC curRecs
PUBLIC curCount
PUBLIC viewRows
PUBLIC viewCount
PUBLIC groupCount
PUBLIC sortField
PUBLIC sortDesc
PUBLIC curTab
PUBLIC cpuTotal
PUBLIC memLoad

MAXAPPS EQU 512

.data
sortField   dd F_NAME
sortDesc    dd 0
curTab      dd TAB_PROCESSES
bufSize     dq 100000h
WSTR sIdle, <System Idle Process>
WSTR sSystemUser, <SYSTEM>

.data?
recsA       db MAXPROC*RECSIZE dup(?)
recsB       db MAXPROC*RECSIZE dup(?)
viewRows    dd MAXPROC+4 dup(?)     ; >=0 record index, <0 group header (-1-group)
appPids     dd MAXAPPS dup(?)
curRecs     dq ?
prevRecs    dq ?
queryBuf    dq ?
lastTotal   dq ?
lastIdle    dq ?
lastTick    dq ?
dTotal      dq ?
dTick       dq ?
curCount    dd ?
prevCount   dd ?
appCount    dd ?
viewCount   dd ?
groupCount  dd 3 dup(?)
cpuTotal    dd ?
memLoad     dd ?

.code

; rcx = record index -> rax = record pointer
RecPtr PROC
    mov eax, ecx
    imul rax, rax, RECSIZE
    add rax, curRecs
    ret
RecPtr ENDP

; ---- app windows -------------------------------------------------------
FUNC EnumProc, 16
    mov rbx, rcx                    ; hwnd
    call IsWindowVisible
    test eax, eax
    jz ep_done
    call GetShellWindow
    cmp rax, rbx
    je ep_done
    mov rcx, rbx
    mov edx, 4                      ; GW_OWNER
    call GetWindow
    test rax, rax
    jnz ep_done
    mov rcx, rbx
    mov edx, -20                    ; GWL_EXSTYLE
    call GetWindowLongW
    test eax, 80h                   ; WS_EX_TOOLWINDOW
    jnz ep_done
    mov rcx, rbx
    call GetWindowTextLengthW
    test eax, eax
    jz ep_done
    mov dword ptr [rsp+LOC], 0
    mov rcx, rbx
    mov edx, 14                     ; DWMWA_CLOAKED
    lea r8, [rsp+LOC]
    mov r9d, 4
    call DwmGetWindowAttribute
    cmp dword ptr [rsp+LOC], 0
    jne ep_done
    mov rcx, rbx
    lea rdx, [rsp+LOC+4]
    call GetWindowThreadProcessId
    mov eax, appCount
    cmp eax, MAXAPPS
    jae ep_done
    lea rcx, appPids
    mov edx, [rsp+LOC+4]
    mov [rcx+rax*4], edx
    inc appCount
ep_done:
    mov eax, 1
    RETF_ 16
EnumProc ENDP

; ---- owner of a process ------------------------------------------------
; rcx = record pointer. Fills R_USER (left empty when access is denied).
FUNC LookupUser, 1264
    mov rsi, rcx
    mov word ptr [rsi+R_USER], 0
    cmp dword ptr [rsi+R_PID], 4
    ja lu_open
    lea rcx, [rsi+R_USER]
    lea rdx, sSystemUser
    mov r8d, USERCHARS
    call lstrcpynW
    jmp lu_done
lu_open:
    mov ecx, 1000h                  ; PROCESS_QUERY_LIMITED_INFORMATION
    xor edx, edx
    mov r8d, [rsi+R_PID]
    call OpenProcess
    test rax, rax
    jz lu_done
    mov rbx, rax
    mov rcx, rax
    mov edx, 8                      ; TOKEN_QUERY
    lea r8, [rsp+LOC]
    call OpenProcessToken
    test eax, eax
    jz lu_closeproc
    mov rcx, [rsp+LOC]
    mov edx, 1                      ; TokenUser
    lea r8, [rsp+LOC+64]
    mov r9d, 128
    lea rax, [rsp+LOC+8]
    mov [rsp+20h], rax
    call GetTokenInformation
    test eax, eax
    jz lu_closetok
    mov dword ptr [rsp+LOC+12], USERCHARS       ; name length
    mov dword ptr [rsp+LOC+16], 256             ; domain length
    xor ecx, ecx
    mov rdx, [rsp+LOC+64]                       ; sid
    lea r8, [rsi+R_USER]
    lea r9, [rsp+LOC+12]
    lea rax, [rsp+LOC+192]
    mov [rsp+20h], rax
    lea rax, [rsp+LOC+16]
    mov [rsp+28h], rax
    lea rax, [rsp+LOC+20]
    mov [rsp+30h], rax
    call LookupAccountSidW
    test eax, eax
    jnz lu_closetok
    mov word ptr [rsi+R_USER], 0
lu_closetok:
    mov rcx, [rsp+LOC]
    call CloseHandle
lu_closeproc:
    mov rcx, rbx
    call CloseHandle
lu_done:
    RETF_ 1264
LookupUser ENDP

; ---- snapshot ----------------------------------------------------------
FUNC Refresh, 128
    ; swap current and previous
    mov rax, curRecs
    test rax, rax
    jnz rf_swap
    lea rax, recsA
    mov curRecs, rax
    lea rax, recsB
    mov prevRecs, rax
    mov rax, curRecs
rf_swap:
    mov rcx, prevRecs
    mov prevRecs, rax
    mov curRecs, rcx
    mov eax, curCount
    mov prevCount, eax

    cmp queryBuf, 0
    jne rf_query
rf_alloc:
    xor ecx, ecx
    mov rdx, bufSize
    mov r8d, 3000h                  ; MEM_COMMIT | MEM_RESERVE
    mov r9d, 4                      ; PAGE_READWRITE
    call VirtualAlloc
    mov queryBuf, rax
    test rax, rax
    jz rf_fail
rf_query:
    mov ecx, 5                      ; SystemProcessInformation
    mov rdx, queryBuf
    mov r8, bufSize
    lea r9, [rsp+LOC]
    call NtQuerySystemInformation
    cmp eax, 0C0000004h             ; STATUS_INFO_LENGTH_MISMATCH
    jne rf_got
    mov rcx, queryBuf
    xor edx, edx
    mov r8d, 8000h                  ; MEM_RELEASE
    call VirtualFree
    mov queryBuf, 0
    shl bufSize, 1
    cmp bufSize, 4000000h
    jbe rf_alloc
    jmp rf_fail
rf_got:
    test eax, eax
    js rf_fail

    ; system-wide times: idle, kernel (includes idle), user
    lea rcx, [rsp+LOC+16]
    lea rdx, [rsp+LOC+24]
    lea r8, [rsp+LOC+32]
    call GetSystemTimes
    mov rax, [rsp+LOC+24]
    add rax, [rsp+LOC+32]
    mov rcx, rax
    sub rax, lastTotal
    mov lastTotal, rcx
    test rax, rax
    jnz rf_haveTotal
    mov eax, 1
rf_haveTotal:
    mov dTotal, rax
    mov rax, [rsp+LOC+16]
    mov rcx, rax
    sub rax, lastIdle
    mov lastIdle, rcx
    mov rcx, dTotal
    sub rcx, rax
    jns rf_busyOk
    xor ecx, ecx
rf_busyOk:
    imul rax, rcx, 100
    xor edx, edx
    div dTotal
    mov cpuTotal, eax

    call GetTickCount64
    mov rcx, rax
    sub rax, lastTick
    mov lastTick, rcx
    test rax, rax
    jnz rf_haveTick
    mov eax, 1
rf_haveTick:
    mov dTick, rax

    mov dword ptr [rsp+LOC+48], 64  ; MEMORYSTATUSEX.dwLength
    lea rcx, [rsp+LOC+48]
    call GlobalMemoryStatusEx
    mov eax, [rsp+LOC+52]
    mov memLoad, eax

    mov appCount, 0
    lea rcx, EnumProc
    xor edx, edx
    call EnumWindows

    mov rsi, queryBuf               ; SYSTEM_PROCESS_INFORMATION
    mov rdi, curRecs
    xor r12d, r12d                  ; count
rf_loop:
    cmp r12d, MAXPROC
    jae rf_done
    mov rax, [rsi+80]
    mov [rdi+R_PID], eax
    mov rax, [rsi+88]
    mov [rdi+R_PPID], eax
    mov rax, [rsi+32]
    mov [rdi+R_CREATE], rax
    mov rax, [rsi+40]
    add rax, [rsi+48]
    mov [rdi+R_CPUTIME], rax
    mov rax, [rsi+232]
    add rax, [rsi+240]
    mov [rdi+R_IOBYTES], rax
    mov rax, [rsi+8]
    mov [rdi+R_MEM], rax
    mov eax, [rsi+4]
    mov [rdi+R_THREADS], eax
    mov eax, [rsi+96]
    mov [rdi+R_HANDLES], eax
    mov eax, [rsi+100]
    mov [rdi+R_SESSION], eax

    ; name (the source is not guaranteed to be terminated)
    cmp qword ptr [rsi+64], 0
    je rf_idleName
    movzx eax, word ptr [rsi+56]
    shr eax, 1                      ; characters
    inc eax                         ; lstrcpynW count includes the terminator
    cmp eax, NAMECHARS
    jbe rf_lenOk
    mov eax, NAMECHARS
rf_lenOk:
    mov r8d, eax
    lea rcx, [rdi+R_NAME]
    mov rdx, [rsi+64]
    call lstrcpynW
    jmp rf_named
rf_idleName:
    lea rcx, [rdi+R_NAME]
    lea rdx, sIdle
    mov r8d, NAMECHARS
    call lstrcpynW
rf_named:

    ; suspended = every thread waiting with reason Suspended
    xor ebx, ebx
    mov ecx, [rsi+4]
    test ecx, ecx
    jz rf_suspStore
    lea rdx, [rsi+256]
rf_thread:
    cmp dword ptr [rdx+68], 5       ; ThreadState Waiting
    jne rf_suspStore
    cmp dword ptr [rdx+72], 5       ; WaitReason Suspended
    jne rf_suspStore
    add rdx, 80
    dec ecx
    jnz rf_thread
    mov ebx, 1
rf_suspStore:
    mov [rdi+R_SUSP], ebx

    ; match against the previous snapshot
    mov r13, prevRecs
    mov ecx, prevCount
    mov eax, [rdi+R_PID]
    mov rdx, [rdi+R_CREATE]
rf_find:
    test ecx, ecx
    jz rf_new
    cmp [r13+R_PID], eax
    jne rf_findNext
    cmp [r13+R_CREATE], rdx
    je rf_found
rf_findNext:
    add r13, RECSIZE
    dec ecx
    jmp rf_find

rf_found:
    mov rax, [rdi+R_CPUTIME]
    sub rax, [r13+R_CPUTIME]
    jns rf_cpuOk
    xor eax, eax
rf_cpuOk:
    imul rax, rax, 1000
    xor edx, edx
    div dTotal
    cmp rax, 1000
    jbe rf_cpuStore
    mov eax, 1000
rf_cpuStore:
    mov [rdi+R_CPU], eax
    mov rax, [rdi+R_IOBYTES]
    sub rax, [r13+R_IOBYTES]
    jns rf_ioOk
    xor eax, eax
rf_ioOk:
    imul rax, rax, 1000
    xor edx, edx
    div dTick
    mov [rdi+R_IORATE], rax
    lea rcx, [rdi+R_USER]
    lea rdx, [r13+R_USER]
    mov r8d, USERCHARS
    call lstrcpynW
    jmp rf_group

rf_new:
    mov dword ptr [rdi+R_CPU], 0
    mov qword ptr [rdi+R_IORATE], 0
    mov rcx, rdi
    call LookupUser

rf_group:
    mov eax, [rdi+R_PID]
    mov ebx, GRP_APP
    mov ecx, appCount
    lea rdx, appPids
rf_isApp:
    test ecx, ecx
    jz rf_notApp
    dec ecx
    cmp [rdx+rcx*4], eax
    je rf_groupStore
    jmp rf_isApp
rf_notApp:
    mov ebx, GRP_SYSTEM
    cmp eax, 4
    jbe rf_groupStore
    cmp dword ptr [rdi+R_SESSION], 0
    je rf_groupStore
    mov ebx, GRP_BACK
rf_groupStore:
    mov [rdi+R_GROUP], ebx

    inc r12d
    add rdi, RECSIZE
    mov eax, [rsi]                  ; NextEntryOffset
    test eax, eax
    jz rf_done
    add rsi, rax
    jmp rf_loop

rf_done:
    mov curCount, r12d
    RETF_ 128
rf_fail:
    mov curCount, 0
    RETF_ 128
Refresh ENDP

; ---- sorting -----------------------------------------------------------
; rcx, rdx -> pointers to record indices
FUNC Compare, 16
    mov ebx, [rcx]
    mov esi, [rdx]
    mov ecx, ebx
    call RecPtr
    mov rbx, rax
    mov ecx, esi
    call RecPtr
    mov rsi, rax

    mov eax, sortField
    cmp eax, F_NAME
    je cm_name
    cmp eax, F_USER
    je cm_user
    cmp eax, F_PID
    je cm_pid
    cmp eax, F_STATUS
    je cm_status
    cmp eax, F_CPU
    je cm_cpu
    cmp eax, F_MEM
    je cm_mem
    cmp eax, F_IO
    je cm_io
    cmp eax, F_THREADS
    je cm_threads
    mov eax, [rbx+R_HANDLES]
    mov ecx, [rsi+R_HANDLES]
    jmp cm_num
cm_pid:
    mov eax, [rbx+R_PID]
    mov ecx, [rsi+R_PID]
    jmp cm_num
cm_status:
    mov eax, [rbx+R_SUSP]
    mov ecx, [rsi+R_SUSP]
    jmp cm_num
cm_cpu:
    mov eax, [rbx+R_CPU]
    mov ecx, [rsi+R_CPU]
    jmp cm_num
cm_threads:
    mov eax, [rbx+R_THREADS]
    mov ecx, [rsi+R_THREADS]
    jmp cm_num
cm_mem:
    mov rax, [rbx+R_MEM]
    mov rcx, [rsi+R_MEM]
    jmp cm_num
cm_io:
    mov rax, [rbx+R_IORATE]
    mov rcx, [rsi+R_IORATE]
cm_num:
    cmp rax, rcx
    je cm_tie
    mov eax, 1
    ja cm_dir
    mov eax, -1
    jmp cm_dir
cm_name:
    lea rcx, [rbx+R_NAME]
    lea rdx, [rsi+R_NAME]
    call lstrcmpiW
    test eax, eax
    jz cm_tie
    jmp cm_dir
cm_user:
    lea rcx, [rbx+R_USER]
    lea rdx, [rsi+R_USER]
    call lstrcmpiW
    test eax, eax
    jz cm_tie
cm_dir:
    cmp sortDesc, 0
    je cm_out
    neg eax
    jmp cm_out
cm_tie:                             ; stable on screen: order ties by PID
    mov eax, [rbx+R_PID]
    sub eax, [rsi+R_PID]
cm_out:
    RETF_ 16
Compare ENDP

; Shell sort of rcx = array of record indices, edx = count (ignores r8, r9)
FUNC SortRows, 16
    mov rbx, rcx                    ; array
    mov r12d, edx                   ; count
    mov r13d, edx                   ; gap
so_gap:
    shr r13d, 1
    jz so_done
    mov r14d, r13d                  ; i
so_next:
    cmp r14d, r12d
    jae so_gap
    mov eax, [rbx+r14*4]
    mov [rsp+LOC], eax              ; value being placed
    mov r15d, r14d                  ; j
so_shift:
    cmp r15d, r13d
    jb so_place
    mov eax, r15d
    sub eax, r13d
    lea rcx, [rbx+rax*4]
    lea rdx, [rsp+LOC]
    call Compare
    test eax, eax
    jle so_place
    mov eax, r15d
    sub eax, r13d
    mov ecx, [rbx+rax*4]
    mov [rbx+r15*4], ecx
    sub r15d, r13d
    jmp so_shift
so_place:
    mov eax, [rsp+LOC]
    mov [rbx+r15*4], eax
    inc r14d
    jmp so_next
so_done:
    RETF_ 16
SortRows ENDP

; Rebuild viewRows for the current tab and sort order
FUNC BuildView, 16
    xor r15d, r15d                  ; rows written
    cmp curTab, TAB_DETAILS
    jne bv_grouped

    lea rdi, viewRows
    xor ecx, ecx
bv_all:
    cmp ecx, curCount
    jae bv_allSort
    mov [rdi+rcx*4], ecx
    inc ecx
    jmp bv_all
bv_allSort:
    mov r15d, ecx
    mov rcx, rdi
    mov edx, r15d
    call SortRows
    jmp bv_done

bv_grouped:
    xor r12d, r12d                  ; group
bv_group:
    lea rdi, viewRows
    mov eax, r15d
    lea rdi, [rdi+rax*4]            ; header slot
    mov eax, -1
    sub eax, r12d
    mov [rdi], eax
    inc r15d
    xor r13d, r13d                  ; members
    xor r14d, r14d                  ; record index
bv_scan:
    cmp r14d, curCount
    jae bv_sort
    mov ecx, r14d
    call RecPtr
    cmp [rax+R_GROUP], r12d
    jne bv_skip
    lea rcx, viewRows
    mov eax, r15d
    mov [rcx+rax*4], r14d
    inc r15d
    inc r13d
bv_skip:
    inc r14d
    jmp bv_scan
bv_sort:
    lea rax, groupCount
    mov [rax+r12*4], r13d
    lea rcx, [rdi+4]
    mov edx, r13d
    call SortRows
    inc r12d
    cmp r12d, 3
    jb bv_group
bv_done:
    mov viewCount, r15d
    RETF_ 16
BuildView ENDP

END
