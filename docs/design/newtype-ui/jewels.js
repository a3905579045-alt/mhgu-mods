const bodies=[
 '',
 'M15 4H41L47 12L39 26L47 40L45 48H11L9 40L17 26L9 12Z',
 'M11 4H45L53 12L44 26L53 39L50 48H6L3 39L12 26L3 12Z',
 'M10 4H46L54 12L47 26L54 39L51 48H5L2 39L9 26L2 12Z',
 'M9 4H47L54 11L50 26L54 39L52 48H4L2 39L6 26L2 11Z']

// Silhouette, dark facets, lit facets, pale edges, and the upper-left glint.
// These are individual cuts, readable even when the icon is drawn at 24px.
const cutsByGrade=[null,
 ['M32 5L43 13L40 24L32 33L24 24L21 13Z',
  'M32 5L43 13L38 14ZM38 14L43 13L40 24L32 33ZM26 14L32 33L24 24Z',
  'M21 13L32 5L26 14ZM26 14L38 14L32 24Z',
  'M26 14L32 5L38 14L32 10ZM21 13L26 14L24 24Z',
  'M23 12L31 7L27 12L32 14L25 14Z'],
 ['M24 4H40L49 14L41 26L32 34L23 26L15 14Z',
  'M40 4L49 14L40 13ZM40 13L49 14L41 26L32 34ZM24 13L32 34L23 26Z',
  'M24 13L32 7L40 13L32 24ZM15 14L24 4V13Z',
  'M24 4H40L32 8L24 13ZM15 14L24 13L23 26Z',
  'M18 13L24 6L23 12L30 14H23Z'],
 ['M20 4H44L54 14L44 28L36 34H28L20 28L10 14Z',
  'M44 4L54 14H43ZM54 14L44 28L36 34L43 14ZM21 14L28 34L20 28ZM32 24L43 14L36 34Z',
  'M10 14L20 4L21 14ZM21 14L32 7L43 14L32 24ZM28 34L32 24L36 34Z',
  'M20 4H44L32 8L21 14ZM10 14H21L20 28ZM21 14L32 24L28 34Z',
  'M13 13L20 6L19 12L31 14H18Z'],
 ['M16 4H48L57 12L54 21L42 34H22L10 21L7 12Z',
  'M48 4L57 12L46 13ZM46 13L57 12L54 21L42 34ZM18 13L22 34L10 21ZM32 25L46 13L42 34Z',
  'M7 12L16 4L18 13ZM18 13L25 8H39L46 13L32 25ZM22 34L32 25L42 34Z',
  'M16 4H48L39 8H25L18 13ZM7 12L18 13L10 21ZM18 13L32 25L22 34Z',
  'M10 12L16 6L18 11L30 13H17ZM24 5H40L26 7Z']
]
const stoneColors=['','#66daca','#fc8877','#89bfff','#d598f6']

// Each grade owns one outline and one stone. The socket uses the same outline
// for its recess. Both loose and mounted views reference the actual stone.
function jewelSymbols(){
 return cutsByGrade.slice(1).map(([outline,shade,light,edge,glint],i)=>{
  const grade=i+1
  return `<path id="cut-${grade}" d="${outline}" stroke-linejoin="round"/>
   <g id="stone-${grade}">
    <use href="#cut-${grade}" fill="currentColor" stroke="#100c0c" stroke-width="2.6"/>
    <path d="${shade}" fill="#0f0a26" opacity=".54"/>
    <path d="${light}" fill="#fff" opacity=".22"/>
    <path d="${edge}" fill="#f1ffff" opacity=".45"/>
    <path d="${glint}" fill="#fff" opacity=".93"/>
    <use href="#cut-${grade}" fill="none" stroke="currentColor" stroke-width=".9"/>
   </g>`
 }).join('')
}
const jewelAtlas=`<svg width="0" height="0" aria-hidden="true" style="position:absolute;pointer-events:none"><defs>${jewelSymbols()}</defs></svg>`
// The carrier never rescales a stone. The silhouette of a matching jewel cuts the recess.
function inlay(grade,tint,cap=0){
 const hole=cap?`<use href="#cut-${cap}" fill="#12110d" stroke="#100e0b" stroke-width="2.6"/>`:''
 const jewel=grade?`<use href="#stone-${grade}" color="${tint}" data-jewel="${grade}"/>`:''
 return `<g transform="translate(28 19) scale(.74) translate(-32 -19)">${hole}${jewel}</g>`
}
function rankMarks(cap,level,tint,mounted){
 const cx=28,cy=mounted?34:33
 const pitch=mounted?[0,0,22,14,11.75][cap]:8.8
 const width=mounted?(cap<4?5.6:4.75):3.68,height=mounted?9:7
 return Array.from({length:cap},(_,i)=>{
   const x=+(cx+(i-(cap-1)/2)*pitch).toFixed(2)
   const marker=mounted?`data-tooth="${i<level?'on':'off'}"`:`data-rank="${i+1}"`
   return `<path ${marker} d="M${x} ${cy}l${width} ${height}h-${2*width}Z" fill="${i<level?tint:'#171611'}" stroke="#17140f" stroke-width="1.25" stroke-linejoin="round"/>`
 }).join('')
}
function looseStone(grade,tint=stoneColors[grade],closeup=false){
 return `<svg class="glyph looseStone" role="img" aria-label="${grade}级珠" data-grade="${grade}" viewBox="${closeup?'4 3 48 40':'-4 0 64 52'}">
  ${inlay(grade,tint)}${rankMarks(grade,grade,tint,false)}
 </svg>`
}
function slot(cap,grade,kind='weapon',tint=stoneColors[grade]){
 const label=cap+'级'+(kind==='weapon'?'武器':'防具')+'孔，'+(grade?grade+'级珠':'空槽')
 return `<svg class="glyph" viewBox="-4 0 64 52" role="img" aria-label="${label}">
  <path d="${bodies[cap]}" fill="#6f6d61" stroke="#100f0b" stroke-width="2.8" stroke-linejoin="round"/>
  <path d="${bodies[cap]}" fill="none" stroke="#aaa495" stroke-width="1" stroke-linejoin="round"/>
  ${inlay(grade,tint,cap)}${rankMarks(cap,grade,tint,true)}
 </svg>`
}
