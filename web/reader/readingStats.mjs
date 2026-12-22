// Explicit, per-tab opt-in. No clock, raw events, persistence, or networking.
const slug=/^[a-z][a-z0-9-]{0,62}$/;
const actions=new Set(['chapter_opens','page_turns','authored_note_opens']);
const MAX_CHAPTERS=250;
const MAX_PER_COUNT=9999;
export function createReadingStats(){
  let enabled=false;
  const records=new Map();
  return {
    get enabled(){return enabled;},
    get size(){return records.size;},
    start(){enabled=true;},
    stop(){enabled=false;},
    clear(){enabled=false;records.clear();},
    clearEdition(workId,editionId){
      let removed=0;
      for(const [key,row] of records){
        if(row.work_id===workId&&row.edition_id===editionId){
          records.delete(key);removed++;
        }
      }
      return removed;
    },
    record(action,view){
      if(!enabled||!actions.has(action))return;
      const work_id=view?.work?.id,edition_id=view?.edition?.id,chapter_id=view?.chapter?.id;
      if(![work_id,edition_id,chapter_id].every(id=>typeof id==='string'&&slug.test(id)))return;
      const key=work_id+'/'+edition_id+'/'+chapter_id;
      let row=records.get(key);
      if(!row){
        if(records.size>=MAX_CHAPTERS)return;
        row={work_id,edition_id,chapter_id,chapter_opens:0,page_turns:0,authored_note_opens:0};
        records.set(key,row);
      }
      row[action]=Math.min(MAX_PER_COUNT,row[action]+1);
    },
    report(){
      return {version:1,chapters:[...records.keys()].sort().map(key=>({...records.get(key)}))};
    },
  };
}
