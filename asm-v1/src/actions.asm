; Things you can do to a process
option casemap:none
include mote.inc

EXTERN OpenProcess:PROC
EXTERN TerminateProcess:PROC
EXTERN GetProcessTimes:PROC
EXTERN GetCurrentProcessId:PROC
EXTERN GetCurrentProcess:PROC
EXTERN IsProcessCritical:PROC
EXTERN SetPriorityClass:PROC
EXTERN QueryFullProcessImageNameW:PROC
EXTERN NtSuspendProcess:PROC
EXTERN NtResumeProcess:PROC
EXTERN CloseHandle:PROC
EXTERN lstrcpynW:PROC
EXTERN wsprintfW:PROC
EXTERN MessageBoxW:PROC
EXTERN ShellExecuteW:PROC
EXTERN ShellExecuteExW:PROC
EXTERN OpenProcessToken:PROC
EXTERN LookupPrivilegeValueW:PROC
EXTERN AdjustTokenPrivileges:PROC
EXTERN RecPtr:PROC
EXTERN curCount:DWORD
EXTERN hMain:QWORD

PUBLIC SetTarget
PUBLIC EndTarget
PUBLIC EndTree
PUBLIC SuspendTarget
PUBLIC ResumeTarget
PUBLIC PriorityTarget
PUBLIC OpenLocation
PUBLIC ShowProps
PUBLIC SearchOnline
PUBLIC EnableDebugPrivilege

.data
prioClass   dd 100h, 80h, 8000h, 20h, 4000h, 40h   ; realtime .. low
WSTR sTitle, <Mote>
WSTR sOpen, <open>
WSTR sProps, <properties>
WSTR sExplorer, <explorer.exe>
WSTR sDebugPriv, <SeDebugPrivilege>
WSTR sDenied, <Windows refused. The process may have exited, or it needs Options then Restart as administrator.>
WSTR sCritical, <This is a Windows system process. Ending it can crash or restart your PC. End it anyway?>
WSTR sTreeAsk, <End this process and every process it started?>
WSTR sNoPath, <The file path of this process is not available.>
fSelect     dw '/','s','e','l','e','c','t',',','"','%','s','"',0
fSearch     dw 'h','t','t','p','s',':','/','/','w','w','w','.','b','i','n','g','.','c','o','m'
            dw '/','s','e','a','r','c','h','?','q','=','%','s',0

.data?
tgtPid      dd ?
tgtGroup    dd ?
tgtCreate   dq ?
tgtName     dw NAMECHARS dup(?)
treeList    dd MAXPROC dup(?)       ; record indices, valid only while building
treePid     dd MAXPROC dup(?)
treeCreate  dq MAXPROC dup(?)
treeCount   dd ?
pathBuf     dw 1024 dup(?)
paramBuf    dw 1100 dup(?)

.code

; rcx = record pointer. Actions work on this copy, so a refresh cannot retarget them.
FUNC SetTarget, 16
    mov rsi, rcx
    mov eax, [rsi+R_PID]
    mov tgtPid, eax
    mov eax, [rsi+R_GROUP]
    mov tgtGroup, eax
    mov rax, [rsi+R_CREATE]
    mov tgtCreate, rax
    lea rcx, tgtName
    lea rdx, [rsi+R_NAME]
    mov r8d, NAMECHARS
    call lstrcpynW
    RETF_ 16
SetTarget ENDP

FUNC ShowDenied, 16
    mov rcx, hMain
    lea rdx, sDenied
    lea r8, sTitle
    mov r9d, 30h                    ; MB_ICONWARNING
    call MessageBoxW
    RETF_ 16
ShowDenied ENDP

; rcx = question -> eax = 1 if the user said yes (default is No)
FUNC Confirm, 16
    mov rdx, rcx
    mov rcx, hMain
    lea r8, sTitle
    mov r9d, 134h                   ; YESNO | ICONWARNING | DEFBUTTON2
    call MessageBoxW
    cmp eax, 6                      ; IDYES
    sete al
    movzx eax, al
    RETF_ 16
Confirm ENDP

; ecx = pid, rdx = expected creation time, r8d = access
; -> rax = handle, or 0 if gone or the pid now belongs to another process
FUNC OpenSame, 48
    mov r12d, ecx
    mov r13, rdx
    mov ecx, r8d
    or ecx, 1000h                   ; PROCESS_QUERY_LIMITED_INFORMATION
    xor edx, edx
    mov r8d, r12d
    call OpenProcess
    test rax, rax
    jz os_out
    mov rbx, rax
    mov rcx, rax
    lea rdx, [rsp+LOC]
    lea r8, [rsp+LOC+8]
    lea r9, [rsp+LOC+16]
    lea rax, [rsp+LOC+24]
    mov [rsp+20h], rax
    call GetProcessTimes
    test eax, eax
    jz os_bad
    cmp [rsp+LOC], r13
    jne os_bad
    mov rax, rbx
    jmp os_out
os_bad:
    mov rcx, rbx
    call CloseHandle
    xor eax, eax
os_out:
    RETF_ 48
OpenSame ENDP

; ecx = access -> rax = handle to the target (reports failure itself)
FUNC OpenTarget, 16
    mov r8d, ecx
    mov ecx, tgtPid
    mov rdx, tgtCreate
    call OpenSame
    mov rbx, rax
    test rax, rax
    jnz ot_out
    call ShowDenied
ot_out:
    mov rax, rbx
    RETF_ 16
OpenTarget ENDP

FUNC EndTarget, 16
    cmp tgtPid, 4
    jbe et_out
    mov ecx, 1                      ; PROCESS_TERMINATE
    call OpenTarget
    test rax, rax
    jz et_out
    mov rbx, rax
    mov dword ptr [rsp+LOC], 0
    mov rcx, rax
    lea rdx, [rsp+LOC]
    call IsProcessCritical
    cmp dword ptr [rsp+LOC], 0
    jne et_ask
    cmp tgtGroup, GRP_SYSTEM
    jne et_kill
et_ask:
    lea rcx, sCritical
    call Confirm
    test eax, eax
    jz et_close
et_kill:
    mov rcx, rbx
    mov edx, 1
    call TerminateProcess
    test eax, eax
    jnz et_close
    call ShowDenied
et_close:
    mov rcx, rbx
    call CloseHandle
et_out:
    RETF_ 16
EndTarget ENDP

; Terminate the target and all of its descendants
FUNC EndTree, 16
    cmp tgtPid, 4
    jbe tr_out
    lea rcx, sTreeAsk
    call Confirm
    test eax, eax
    jz tr_out

    ; seed the list with the target's current record
    mov treeCount, 0
    xor r12d, r12d
tr_seed:
    cmp r12d, curCount
    jae tr_out
    mov ecx, r12d
    call RecPtr
    mov ecx, [rax+R_PID]
    cmp ecx, tgtPid
    jne tr_seedNext
    mov rcx, [rax+R_CREATE]
    cmp rcx, tgtCreate
    je tr_seeded
tr_seedNext:
    inc r12d
    jmp tr_seed
tr_seeded:
    mov treeList, r12d
    mov treeCount, 1
    mov esi, [rax+R_GROUP]          ; non-zero system flag collected below
    xor edi, edi
    cmp esi, GRP_SYSTEM
    sete dil                        ; edi = tree touches a system process

    xor r13d, r13d                  ; list position being expanded
tr_expand:
    cmp r13d, treeCount
    jae tr_confirm
    lea rax, treeList
    mov ecx, [rax+r13*4]
    call RecPtr
    mov r14, rax                    ; parent
    xor r12d, r12d
tr_child:
    cmp r12d, curCount
    jae tr_nextParent
    mov ecx, r12d
    call RecPtr
    mov ecx, [rax+R_PPID]
    cmp ecx, [r14+R_PID]
    jne tr_childNext
    cmp dword ptr [rax+R_PID], 4
    jbe tr_childNext
    mov rcx, [rax+R_CREATE]         ; a child is never older than its parent
    cmp rcx, [r14+R_CREATE]
    jb tr_childNext
    lea rdx, treeList               ; skip if already listed
    mov ecx, treeCount
tr_dup:
    dec ecx
    js tr_add
    cmp [rdx+rcx*4], r12d
    je tr_childNext
    jmp tr_dup
tr_add:
    mov ecx, treeCount
    mov [rdx+rcx*4], r12d
    inc treeCount
    cmp dword ptr [rax+R_GROUP], GRP_SYSTEM
    jne tr_childNext
    mov edi, 1
tr_childNext:
    inc r12d
    jmp tr_child
tr_nextParent:
    inc r13d
    jmp tr_expand

tr_confirm:
    xor r13d, r13d
tr_freeze:
    cmp r13d, treeCount
    jae tr_frozen
    lea rax, treeList
    mov ecx, [rax+r13*4]
    call RecPtr
    mov ecx, [rax+R_PID]
    lea rdx, treePid
    mov [rdx+r13*4], ecx
    mov rcx, [rax+R_CREATE]
    lea rdx, treeCreate
    mov [rdx+r13*8], rcx
    inc r13d
    jmp tr_freeze
tr_frozen:
    test edi, edi
    jz tr_killAll
    lea rcx, sCritical
    call Confirm
    test eax, eax
    jz tr_out
tr_killAll:
    call GetCurrentProcessId
    mov r15d, eax
    xor r13d, r13d
    xor r14d, r14d                  ; failures
tr_kill:
    cmp r13d, treeCount
    jae tr_report
    lea rax, treePid
    mov ecx, [rax+r13*4]
    cmp ecx, r15d                   ; never end ourselves
    je tr_killNext
    lea rax, treeCreate
    mov rdx, [rax+r13*8]
    mov r8d, 1
    call OpenSame
    test rax, rax
    jz tr_failed
    mov rbx, rax
    mov rcx, rax
    mov edx, 1
    call TerminateProcess
    mov esi, eax
    mov rcx, rbx
    call CloseHandle
    test esi, esi
    jnz tr_killNext
tr_failed:
    inc r14d
tr_killNext:
    inc r13d
    jmp tr_kill
tr_report:
    test r14d, r14d
    jz tr_out
    call ShowDenied
tr_out:
    RETF_ 16
EndTree ENDP

FUNC SuspendTarget, 16
    call GetCurrentProcessId
    cmp tgtPid, eax
    je su_out
    cmp tgtPid, 4
    jbe su_out
    cmp tgtGroup, GRP_SYSTEM
    jne su_go
    lea rcx, sCritical
    call Confirm
    test eax, eax
    jz su_out
su_go:
    mov ecx, 800h                   ; PROCESS_SUSPEND_RESUME
    call OpenTarget
    test rax, rax
    jz su_out
    mov rbx, rax
    mov rcx, rax
    call NtSuspendProcess
    mov rcx, rbx
    call CloseHandle
su_out:
    RETF_ 16
SuspendTarget ENDP

FUNC ResumeTarget, 16
    mov ecx, 800h
    call OpenTarget
    test rax, rax
    jz re_out
    mov rbx, rax
    mov rcx, rax
    call NtResumeProcess
    mov rcx, rbx
    call CloseHandle
re_out:
    RETF_ 16
ResumeTarget ENDP

; ecx = 0 (realtime) .. 5 (low)
FUNC PriorityTarget, 16
    mov esi, ecx
    mov ecx, 200h                   ; PROCESS_SET_INFORMATION
    call OpenTarget
    test rax, rax
    jz pr_out
    mov rbx, rax
    mov rcx, rax
    lea rax, prioClass
    mov edx, [rax+rsi*4]
    call SetPriorityClass
    test eax, eax
    jnz pr_close
    call ShowDenied
pr_close:
    mov rcx, rbx
    call CloseHandle
pr_out:
    RETF_ 16
PriorityTarget ENDP

; -> eax = 1 and pathBuf filled, or 0 after telling the user
FUNC TargetPath, 16
    xor edi, edi
    mov ecx, tgtPid
    mov rdx, tgtCreate
    xor r8d, r8d
    call OpenSame
    test rax, rax
    jz tp_none
    mov rbx, rax
    mov dword ptr [rsp+LOC], 1024
    mov rcx, rax
    xor edx, edx
    lea r8, pathBuf
    lea r9, [rsp+LOC]
    call QueryFullProcessImageNameW
    mov edi, eax
    mov rcx, rbx
    call CloseHandle
    test edi, edi
    jnz tp_out
tp_none:
    mov rcx, hMain
    lea rdx, sNoPath
    lea r8, sTitle
    mov r9d, 40h
    call MessageBoxW
tp_out:
    mov eax, edi
    RETF_ 16
TargetPath ENDP

FUNC OpenLocation, 16
    call TargetPath
    test eax, eax
    jz ol_out
    lea rcx, paramBuf
    lea rdx, fSelect
    lea r8, pathBuf
    call wsprintfW
    mov rcx, hMain
    lea rdx, sOpen
    lea r8, sExplorer
    lea r9, paramBuf
    mov qword ptr [rsp+20h], 0
    mov dword ptr [rsp+28h], 1      ; SW_SHOWNORMAL
    call ShellExecuteW
ol_out:
    RETF_ 16
OpenLocation ENDP

FUNC ShowProps, 112
    call TargetPath
    test eax, eax
    jz sp_out
    lea rdi, [rsp+LOC]              ; SHELLEXECUTEINFOW
    xor eax, eax
    mov ecx, 14
    rep stosq
    mov dword ptr [rsp+LOC], 112
    mov dword ptr [rsp+LOC+4], 0Ch  ; SEE_MASK_INVOKEIDLIST
    mov rax, hMain
    mov [rsp+LOC+8], rax
    lea rax, sProps
    mov [rsp+LOC+16], rax
    lea rax, pathBuf
    mov [rsp+LOC+24], rax
    mov dword ptr [rsp+LOC+48], 1
    lea rcx, [rsp+LOC]
    call ShellExecuteExW
sp_out:
    RETF_ 112
ShowProps ENDP

FUNC SearchOnline, 16
    lea rcx, paramBuf
    lea rdx, fSearch
    lea r8, tgtName
    call wsprintfW
    mov rcx, hMain
    lea rdx, sOpen
    lea r8, paramBuf
    xor r9d, r9d
    mov qword ptr [rsp+20h], 0
    mov dword ptr [rsp+28h], 1
    call ShellExecuteW
    RETF_ 16
SearchOnline ENDP

; Lets an elevated Mote open processes owned by other accounts. No effect otherwise.
FUNC EnableDebugPrivilege, 48
    call GetCurrentProcess
    mov rcx, rax
    mov edx, 28h                    ; ADJUST_PRIVILEGES | QUERY
    lea r8, [rsp+LOC]
    call OpenProcessToken
    test eax, eax
    jz dp_out
    mov dword ptr [rsp+LOC+8], 1    ; PrivilegeCount
    xor ecx, ecx
    lea rdx, sDebugPriv
    lea r8, [rsp+LOC+12]
    call LookupPrivilegeValueW
    mov dword ptr [rsp+LOC+20], 2   ; SE_PRIVILEGE_ENABLED
    mov rcx, [rsp+LOC]
    xor edx, edx
    lea r8, [rsp+LOC+8]
    xor r9d, r9d
    mov qword ptr [rsp+20h], 0
    mov qword ptr [rsp+28h], 0
    call AdjustTokenPrivileges
    mov rcx, [rsp+LOC]
    call CloseHandle
dp_out:
    RETF_ 48
EnableDebugPrivilege ENDP

END
