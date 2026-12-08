/*
** vdbe_rust.c - Helper functions for Rust VDBE API
**
** These functions provide a stable C interface for Rust FFI
** to interact with SQLite's internal VDBE structures.
*/

#ifndef VDBE_RUST_AMALGAMATION
/* When compiled standalone, include the internal headers */
#include "sqliteInt.h"
#include "vdbeInt.h"
#endif
/* When VDBE_RUST_AMALGAMATION is defined, we're appended to sqlite3.c
** and all internal structures are already available */

/*
** Create a new VDBE program directly, without SQL parsing.
** This creates a minimal Parse context just for VDBE construction.
**
** Returns a new Vdbe pointer on success, or NULL on allocation failure.
*/
SQLITE_API Vdbe *sqlite3_vdbe_create(sqlite3 *db){
  Parse *pParse;
  Vdbe *p;

  if( db==0 ) return 0;

  /* The Parse context stays attached (p->pParse) for as long as the program
  ** is being built. SQLite reaches it through v->pParse when the opcode
  ** array grows (growOpArray), when labels are made and resolved, and when
  ** jump labels are patched in sqlite3VdbeMakeReady (resolveP2Values). It is
  ** freed by sqlite3_vdbe_make_ready() or sqlite3_vdbe_release_parse(). */
  pParse = sqlite3DbMallocZero(db, sizeof(Parse));
  if( pParse==0 ) return 0;
  pParse->db = db;

  p = sqlite3VdbeCreate(pParse);
  if( p==0 ){
    sqlite3DbFree(db, pParse);
    return 0;
  }
  return p;
}

/*
** Free the Parse context created by sqlite3_vdbe_create(), if it is still
** attached. Safe to call more than once.
*/
SQLITE_API void sqlite3_vdbe_release_parse(Vdbe *p){
  Parse *pParse;
  if( p==0 || p->pParse==0 ) return;
  pParse = p->pParse;
  p->pParse = 0;
  sqlite3DbFree(p->db, pParse->aLabel);
  sqlite3DbFree(p->db, pParse);
}

/*
** Prepare a VDBE program for execution.
**
** nMem = number of memory registers needed (pass the highest register + 1)
** nCursor = number of cursors needed
** nVar = number of parameters (the highest OP_Variable P1), which sizes
**        the array sqlite3_bind_*() writes to and OP_Variable reads from
**
** This must be called after all opcodes have been added and before
** sqlite3_step() is called.
*/
/*
** SQLite resolves labels only in P2, and only for opcodes flagged
** OPFLG_JUMP (sqlite3VdbeMakeReady). Its code generator never puts one
** anywhere else, but a built program may:
**   - the P1 and P3 targets of OP_Jump, and the P3 entry point of
**     OP_InitCoroutine;
**   - the P2 target of opcodes that jump without the flag:
**     OP_SorterCompare, OP_SequenceTest, OP_SeekScan.
** Resolve those, or SQLite jumps to aOp[label-1].
*/
static void resolveOtherLabels(Vdbe *p, Parse *pParse){
  int i;
  for(i=0; i<p->nOp; i++){
    VdbeOp *pOp = &p->aOp[i];
    if( pOp->opcode==OP_SorterCompare || pOp->opcode==OP_SequenceTest
     || pOp->opcode==OP_SeekScan
    ){
      if( pOp->p2<0 && ADDR(pOp->p2)<-pParse->nLabel ){
        pOp->p2 = pParse->aLabel[ADDR(pOp->p2)];
      }
    }else if( pOp->opcode==OP_Jump ){
      if( pOp->p1<0 && ADDR(pOp->p1)<-pParse->nLabel ){
        pOp->p1 = pParse->aLabel[ADDR(pOp->p1)];
      }
      if( pOp->p3<0 && ADDR(pOp->p3)<-pParse->nLabel ){
        pOp->p3 = pParse->aLabel[ADDR(pOp->p3)];
      }
    }else if( pOp->opcode==OP_InitCoroutine ){
      if( pOp->p3<0 && ADDR(pOp->p3)<-pParse->nLabel ){
        pOp->p3 = pParse->aLabel[ADDR(pOp->p3)];
      }
    }
  }
}

SQLITE_API void sqlite3_vdbe_make_ready(Vdbe *p, int nMem, int nCursor, int nVar){
  Parse *pParse;

  if( p==0 || p->pParse==0 ) return;

  pParse = p->pParse;
  if( pParse->aLabel ) resolveOtherLabels(p, pParse);
  pParse->nMem = nMem;
  pParse->nTab = nCursor;
  pParse->nVar = nVar;
  pParse->nMaxArg = 0;

  sqlite3VdbeMakeReady(p, pParse);
  sqlite3_vdbe_release_parse(p);
}

/*
** Look up the value of an internal SQLite constant that the Rust side
** mirrors (src/ffi.rs), so a test can check the two agree after SQLite is
** updated. Returns SQLITE_OK and sets *pValue, or SQLITE_NOTFOUND.
*/
SQLITE_API int sqlite3_vdbe_constant(const char *zName, int *pValue){
  static const struct { const char *zName; int iValue; } aConst[] = {
    { "P4_NOTUSED",    P4_NOTUSED },
    { "P4_TRANSIENT",  P4_TRANSIENT },
    { "P4_STATIC",     P4_STATIC },
    { "P4_COLLSEQ",    P4_COLLSEQ },
    { "P4_INT32",      P4_INT32 },
    { "P4_SUBPROGRAM", P4_SUBPROGRAM },
    { "P4_TABLE",      P4_TABLE },
    { "P4_INDEX",      P4_INDEX },
    { "P4_DYNAMIC",    P4_DYNAMIC },
    { "P4_FUNCDEF",    P4_FUNCDEF },
    { "P4_KEYINFO",    P4_KEYINFO },
    { "P4_EXPR",       P4_EXPR },
    { "P4_MEM",        P4_MEM },
    { "P4_VTAB",       P4_VTAB },
    { "P4_INTARRAY",   P4_INTARRAY },
    { "P4_FUNCCTX",    P4_FUNCCTX },
    { "P4_TABLEREF",   P4_TABLEREF },
    { "P4_SUBRTNSIG",  P4_SUBRTNSIG },
    /* sqlite3OpcodeProperty[] has one entry per opcode */
    { "OPCODE_COUNT",  (int)sizeof(sqlite3OpcodeProperty) },
  };
  int i;
  if( zName==0 || pValue==0 ) return SQLITE_MISUSE;
  for(i=0; i<(int)(sizeof(aConst)/sizeof(aConst[0])); i++){
    if( strcmp(aConst[i].zName, zName)==0 ){
      *pValue = aConst[i].iValue;
      return SQLITE_OK;
    }
  }
  return SQLITE_NOTFOUND;
}

/*
** Get the number of opcodes currently in the program.
*/
SQLITE_API int sqlite3_vdbe_op_count(Vdbe *p){
  if( p==0 ) return 0;
  return p->nOp;
}

/*
** Read the opcode number and operands of the opcode at addr as SQLite holds them (after
** sqlite3VdbeMakeReady, jump labels are resolved to addresses).
** Returns SQLITE_OK, or SQLITE_RANGE if addr is out of range.
*/
SQLITE_API int sqlite3_vdbe_op_operands(
  Vdbe *p, int addr, int *opcode, int *p1, int *p2, int *p3, int *p5
){
  VdbeOp *op;
  if( p==0 || addr<0 || addr>=p->nOp ) return SQLITE_RANGE;
  op = &p->aOp[addr];
  *opcode = op->opcode;
  *p1 = op->p1;
  *p2 = op->p2;
  *p3 = op->p3;
  *p5 = op->p5;
  return SQLITE_OK;
}

/*
** An Index with no columns, for the P4 of OP_IdxDelete. OP_IdxDelete reads
** it only when the key is missing, to search for it once more if the index
** has expression columns; with none, it reports SQLITE_CORRUPT_INDEX at
** once. Static: P4_INDEX is never freed.
*/
SQLITE_API Index *sqlite3_vdbe_empty_index(void){
  static Index sEmpty = { .zName = (char*)"ephemeral" };
  return &sEmpty;
}

/*
** Add a call to the SQL function zName with nArg arguments: OP_Function or
** OP_PureFunc (P1 constant mask, P2 first argument, P3 result), OP_AggStep
** or OP_AggInverse (P2 first argument, P3 accumulator), OP_AggFinal (P1
** accumulator) or OP_AggValue (P1 accumulator, P3 result).
**
** If the function reads a collating sequence (SQLITE_FUNC_NEEDCOLL, such as
** min() and max()), SQLite reads it from an OP_CollSeq immediately before
** the call, so one is added (BINARY) unless the previous op is one.
**
** Returns the address of the first op added, or a negative reason:
**   -1 no such function with nArg arguments
**   -2 part of SQL syntax (inline or internal), not callable
**   -3 a window-only function
**   -4 an aggregate, called as a scalar function
**   -5 not an aggregate, used as one
**   -6 no xInverse (AggInverse)
**   -7 no xValue (AggValue)
**   -8 out of memory
*/
SQLITE_API int sqlite3_vdbe_add_function(
  Vdbe *p, int op, int p1, int p2, int p3, int nArg, const char *zName
){
  sqlite3 *db = p->db;
  FuncDef *pDef;
  int addr, isAgg;
  isAgg = op==OP_AggStep || op==OP_AggInverse || op==OP_AggFinal
       || op==OP_AggValue;
  if( nArg<0 || nArg>SQLITE_MAX_FUNCTION_ARG ) return -1;
  pDef = sqlite3FindFunction(db, zName, nArg, ENC(db), 0);
  if( pDef==0 ) return -1;
  if( pDef->funcFlags & (SQLITE_FUNC_INLINE|SQLITE_FUNC_INTERNAL) ) return -2;
  if( pDef->funcFlags & SQLITE_FUNC_WINDOW ) return -3;
  if( !isAgg && pDef->xFinalize!=0 ) return -4;
  if( isAgg && pDef->xFinalize==0 ) return -5;
  if( op==OP_AggInverse && pDef->xInverse==0 ) return -6;
  if( op==OP_AggValue && pDef->xValue==0 ) return -7;

  addr = sqlite3VdbeCurrentAddr(p);
  if( (pDef->funcFlags & SQLITE_FUNC_NEEDCOLL)!=0
   && (addr==0 || p->aOp[addr-1].opcode!=OP_CollSeq)
  ){
    CollSeq *pColl = sqlite3FindCollSeq(db, ENC(db), sqlite3StrBINARY, 0);
    sqlite3VdbeAddOp4(p, OP_CollSeq, 0, 0, 0, (char*)pColl, P4_COLLSEQ);
  }
  switch( op ){
    case OP_Function:
    case OP_PureFunc:
      if( sqlite3VdbeAddFunctionCall(p->pParse, p1, p2, p3, nArg, pDef,
                                     op==OP_PureFunc ? NC_IsCheck : 0)==0 ){
        return -8;
      }
      break;
    case OP_AggStep:
    case OP_AggInverse:
      /* OP_AggInverse must have P1==1, OP_AggStep P1==0 */
      sqlite3VdbeAddOp4(p, op, op==OP_AggInverse, p2, p3, (char*)pDef,
                        P4_FUNCDEF);
      sqlite3VdbeChangeP5(p, (u16)nArg);
      break;
    default: /* OP_AggFinal, OP_AggValue */
      sqlite3VdbeAddOp4(p, op, p1, nArg, op==OP_AggValue ? p3 : 0,
                        (char*)pDef, P4_FUNCDEF);
      break;
  }
  return db->mallocFailed ? -8 : addr;
}

/*
** Add an OP_CollSeq whose P4 is the collating sequence zColl (BINARY,
** NOCASE, RTRIM, or one registered on the connection). Returns the address,
** or -1 if zColl is unknown.
*/
SQLITE_API int sqlite3_vdbe_add_collseq(Vdbe *p, int p1, const char *zColl){
  CollSeq *pColl = sqlite3FindCollSeq(p->db, ENC(p->db), zColl, 0);
  if( pColl==0 || pColl->xCmp==0 ) return -1;
  return sqlite3VdbeAddOp4(p, OP_CollSeq, p1, 0, 0, (char*)pColl, P4_COLLSEQ);
}

/*
** Add an opcode whose P4 is a new KeyInfo (P4_KEYINFO; the program frees it).
**
** nKey key fields, then nExtra more fields (such as a rowid) that compare
** only when the key fields are equal. aSortFlags[i] holds KEYINFO_ORDER_*
** for key field i, and azColl[i] names its collating sequence (BINARY,
** NOCASE, RTRIM, or one registered on the connection). Both have nKey
** entries. BINARY is stored as NULL, as SQLite's code generator does.
**
** Returns the address, or -1 if a collating sequence is unknown (the op is
** not added) or memory runs out.
*/
SQLITE_API int sqlite3_vdbe_add_op4_keyinfo(
  Vdbe *p, int op, int p1, int p2, int p3,
  int nKey, int nExtra, const unsigned char *aSortFlags,
  const char *const *azColl
){
  sqlite3 *db = p->db;
  KeyInfo *pKeyInfo;
  int i;
  if( nKey<0 || nExtra<0 || nKey+nExtra>0xffff ) return -1;
  pKeyInfo = sqlite3KeyInfoAlloc(db, nKey, nExtra);
  if( pKeyInfo==0 ) return -1;
  for(i=0; i<nKey; i++){
    pKeyInfo->aSortFlags[i] = aSortFlags[i];
    if( sqlite3StrICmp(azColl[i], sqlite3StrBINARY)!=0 ){
      CollSeq *pColl = sqlite3FindCollSeq(db, ENC(db), azColl[i], 0);
      if( pColl==0 || pColl->xCmp==0 ){
        sqlite3KeyInfoUnref(pKeyInfo);
        return -1;
      }
      pKeyInfo->aColl[i] = pColl;
    }
  }
  return sqlite3VdbeAddOp4(p, op, p1, p2, p3, (char*)pKeyInfo, P4_KEYINFO);
}

/*
** Get the current VDBE state.
** Returns: 0=INIT, 1=READY, 2=RUN, 3=HALT
*/
SQLITE_API int sqlite3_vdbe_state(Vdbe *p){
  if( p==0 ) return -1;
  return p->eVdbeState;
}

/*
** Set a register to an integer value.
** Returns SQLITE_OK on success, SQLITE_ERROR if register is out of bounds.
**
** Note: Can only be called after sqlite3_vdbe_make_ready().
*/
SQLITE_API int sqlite3_vdbe_set_int(Vdbe *p, int reg, sqlite3_int64 value){
  if( p==0 ) return SQLITE_ERROR;
  if( reg < 1 || reg > p->nMem ) return SQLITE_ERROR;
  sqlite3VdbeMemSetInt64(&p->aMem[reg], value);
  return SQLITE_OK;
}

/*
** Get an integer value from a register.
** Returns the integer value, or 0 if register is out of bounds or not an integer.
**
** Note: Can only be called after sqlite3_vdbe_make_ready().
*/
SQLITE_API sqlite3_int64 sqlite3_vdbe_get_int(Vdbe *p, int reg){
  if( p==0 ) return 0;
  if( reg < 1 || reg > p->nMem ) return 0;
  return sqlite3VdbeIntValue(&p->aMem[reg]);
}

/*
** Set a register to a double (real) value.
*/
SQLITE_API int sqlite3_vdbe_set_double(Vdbe *p, int reg, double value){
  if( p==0 ) return SQLITE_ERROR;
  if( reg < 1 || reg > p->nMem ) return SQLITE_ERROR;
  sqlite3VdbeMemSetDouble(&p->aMem[reg], value);
  return SQLITE_OK;
}

/*
** Get a double value from a register.
*/
SQLITE_API double sqlite3_vdbe_get_double(Vdbe *p, int reg){
  if( p==0 ) return 0.0;
  if( reg < 1 || reg > p->nMem ) return 0.0;
  return sqlite3VdbeRealValue(&p->aMem[reg]);
}

/*
** Set a register to NULL.
*/
SQLITE_API int sqlite3_vdbe_set_null(Vdbe *p, int reg){
  if( p==0 ) return SQLITE_ERROR;
  if( reg < 1 || reg > p->nMem ) return SQLITE_ERROR;
  sqlite3VdbeMemSetNull(&p->aMem[reg]);
  return SQLITE_OK;
}

/*
** Check if a register value is NULL.
*/
SQLITE_API int sqlite3_vdbe_is_null(Vdbe *p, int reg){
  if( p==0 ) return 1;
  if( reg < 1 || reg > p->nMem ) return 1;
  return (p->aMem[reg].flags & MEM_Null) != 0;
}

/*
** Get the number of memory registers allocated.
*/
SQLITE_API int sqlite3_vdbe_mem_count(Vdbe *p){
  if( p==0 ) return 0;
  return p->nMem;
}

/*
** Get the number of cursors allocated.
*/
SQLITE_API int sqlite3_vdbe_cursor_count(Vdbe *p){
  if( p==0 ) return 0;
  return p->nCursor;
}

/*
** Create a label for forward jumps.
** Labels are negative numbers that get resolved later.
**
** Labels live in the Parse context attached by sqlite3_vdbe_create().
*/
SQLITE_API int sqlite3_vdbe_make_label(Vdbe *p){
  if( p==0 || p->pParse==0 ) return 0;
  return sqlite3VdbeMakeLabel(p->pParse);
}

/*
** Resolve a label to a specific address.
*/
SQLITE_API void sqlite3_vdbe_resolve_label(Vdbe *p, int label){
  if( p==0 || p->pParse==0 ) return;
  sqlite3VdbeResolveLabel(p, label);
}

/*
** Test function that creates and runs a simple VDBE program.
** Returns 42 if successful, or a negative error code.
*/
SQLITE_API int sqlite3_vdbe_test_simple(sqlite3 *db){
  Vdbe *p;
  int rc;
  int result = -1;

  /* Create a new VDBE */
  p = sqlite3_vdbe_create(db);
  if( p==0 ) return -2;

  /* Add opcodes: Integer 42 into register 1, then Halt */
  /* Note: address 0 already has OP_Init(0,1) from sqlite3VdbeCreate */
  sqlite3VdbeAddOp2(p, OP_Integer, 42, 1);  /* address 1: r[1] = 42 */
  sqlite3VdbeAddOp2(p, OP_ResultRow, 1, 1); /* address 2: output r[1] */
  sqlite3VdbeAddOp0(p, OP_Halt);            /* address 3: halt */

  /* Prepare for execution */
  sqlite3VdbeSetNumCols(p, 1);
  sqlite3_vdbe_make_ready(p, 2, 0, 0);  /* 2 registers (0 reserved, 1 used), 0 cursors, 0 parameters */

  /* Step through */
  rc = sqlite3_step((sqlite3_stmt*)p);
  if( rc==SQLITE_ROW ){
    result = sqlite3_column_int((sqlite3_stmt*)p, 0);
  }else{
    result = -rc;
  }

  /* Cleanup */
  sqlite3_finalize((sqlite3_stmt*)p);

  return result;
}
