// Sample system. Every box has the same shape: {id, kind, name, desc, code, x, y, w, h, kids}.
// x, y, w, h are in the PARENT's units. The inside of any box is always 1000 units wide,
// so each level has its own small, precise coordinate space however deep it is.
function makeSample(){
  let auto=0;
  const edges=[];
  const N=(kind,name,desc='',kids=[],o={})=>({id:o.id||'s'+(++auto),kind,name,desc,code:o.code||'',x:o.x,y:o.y,w:o.w,h:o.h,kids,cols:o.cols,rows:o.rows,...(o.icon?{icon:o.icon}:{}),...(o.shape?{shape:o.shape}:{}),...(o.color?{color:o.color}:{})});
  const at=(x,y,w,h,o={})=>({x,y,w,h,...o});
  const E=(from,to,label='')=>edges.push({id:'e'+edges.length,from,to,label});
  const field=s=>N('field',...s.split(' : '));
  const fn=(name,ret,code='',kids=[],o={})=>N('method',name,ret,kids,{code,...o});
  const cls=(name,desc,fields,methods,o={})=>N('class',name,desc,[...fields.map(field),...methods],{rows:1,...o});
  const col=(name,type,kids=[],o={})=>N('column',name,type,kids,{code:o.code||'',...o});
  const tbl=(name,desc,cols,o={})=>N('table',name,desc,cols.map(c=>typeof c==='string'?col(...c.split(' : ')):c),{rows:1,...o});
  const step=(id,name,desc,x,y,w,h,code='',kids=[])=>N('step',name,desc,kids,{id,x,y,w,h,code});

  // Orders service, down to the code of one step
  const place=fn('place(cart, customer)','Order','',[
    step('st1','Check the cart','Prices and stock still match',30,55,165,110,'for (const line of cart.lines) {\n  const now = await catalog.quote(line.sku);\n  if (now.price !== line.price) throw new PriceChanged(line.sku);\n  if (now.stock < line.qty) throw new OutOfStock(line.sku);\n}'),
    step('st2','Reserve stock','Held for 15 minutes',285,55,165,110,"const hold = await catalog.reserve(cart.lines, {\n  ttl: minutes(15),\n  key: cart.id,\n});"),
    step('st3','Charge the card','Same key on every retry',540,55,165,110,"const charge = await payments.charge({\n  amount: cart.total(),\n  customer: customer.id,\n  idempotencyKey: `order-${cart.id}`,\n});\n\nif (charge.status === 'declined') {\n  await hold.release();\n  throw new PaymentDeclined(charge.reason);\n}"),
    step('st4','Save and announce','One transaction, then an event',795,55,165,110,"const order = await db.tx(async tx => {\n  const o = await orders.insert(tx, cart, charge);\n  await outbox.add(tx, 'order.placed', o);\n  return o;\n});\nreturn order;"),
  ],{x:40,y:300,w:920,h:230,id:'place'});
  E('st1','st2');E('st2','st3');E('st3','st4');
  const orderService=N('class','OrderService','Places, cancels and looks up orders',[
    N('field','payments','PaymentsClient',[],at(40,90,920,55)),
    N('field','catalog','CatalogClient',[],at(40,155,920,55)),
    N('field','orders','OrderRepository',[],at(40,220,920,55)),
    place,
    fn('cancel(orderId, reason)','void','const order = await orders.get(orderId);\norder.assertCancellable();\nawait payments.refund(order.chargeId);\nawait orders.setStatus(orderId, "cancelled");',[],at(40,545,920,150)),
    fn('find(orderId)','Order','return orders.get(orderId);',[],at(40,710,920,120)),
  ],{id:'OrderService',x:350,y:100,w:290,h:250});
  const checkout=N('component','Checkout','Turns a cart into a paid order',[
    cls('Cart','Lines the customer picked',['id : uuid','lines : CartLine[]'],[fn('total()','Money','return lines.reduce(\n  (sum, l) => sum.plus(l.price.times(l.qty)),\n  Money.zero(currency));')],{id:'Cart',...at(40,100,220,200)}),
    orderService,
    cls('OrderRepository','Reads and writes order rows',['db : Database'],[fn('insert(tx, cart, charge)','Order','INSERT INTO orders (customer_id, status, total)\nVALUES ($1, \'paid\', $2)\nRETURNING *;'),fn('get(orderId)','Order','SELECT * FROM orders WHERE id = $1;')],{id:'OrderRepo',...at(730,100,230,200)}),
    cls('PaymentsClient','Calls the payments service',['baseUrl : string'],[fn('charge(request)','Charge','return http.post("/charges", request);')],{id:'PayClient',...at(390,460,210,170)}),
  ],{id:'checkout',...at(360,100,280,190)});
  E('OrderService','Cart','reads');E('OrderService','OrderRepo','saves with');E('OrderService','PayClient','charges with');
  const orders=N('service','Orders service','Takes a cart and gets it paid for',[
    N('component','Orders API','REST endpoints for the apps',[
      cls('OrdersController','HTTP in, JSON out',[],[fn('POST /orders','201 Order','const cart = await carts.load(req.body.cartId);\nconst order = await service.place(cart, req.customer);\nres.status(201).json(order);'),fn('GET /orders/:id','200 Order','res.json(await service.find(req.params.id));')],{id:'OrdersCtl',...at(80,110,380,300)}),
      cls('AuthGuard','Checks the session token',['keys : KeySet'],[fn('verify(token)','Customer','return jwt.verify(token, keys);')],{id:'Auth',...at(560,110,360,300)}),
    ],{id:'ordersapi',...at(40,100,240,190)}),
    checkout,
    N('component','Order history','Search and past orders',[],{id:'history',cols:2,...at(40,430,240,190)}),
    N('component','Outbox relay','Publishes saved events',[
      cls('OutboxRelay','Polls, publishes, marks as sent',['interval : 250 ms'],[fn('tick()','void','const batch = await outbox.unsent(100);\nawait stream.publish(batch);\nawait outbox.markSent(batch);')],at(300,100,400,420)),
    ],{id:'outbox',...at(720,430,240,190)}),
    N('note','Outbox means a paid order is never lost, even if the event stream is down.','',[],at(530,440,165,145)),
  ],{id:'orders',icon:'shopping-cart',...at(320,40,250,190)});
  E('OrdersCtl','Auth','guarded by');E('ordersapi','checkout','places orders');E('ordersapi','history','reads');

  // Orders database: an ERD, with a state machine inside one column
  const S=(id,name,desc,x,y)=>N('state',name,desc,[],{id,x,y,w:120,h:70,shape:'pill'});
  const status=col('status','enum, not null',[S('q1','pending','Cart submitted',60,65),S('q2','paid','Charge succeeded',300,65),S('q3','shipped','Left the warehouse',540,65),S('q4','delivered','Carrier confirmed',780,65)],{id:'status',x:40,y:255,w:920,h:195});
  E('q1','q2','charged');E('q2','q3','picked');E('q3','q4','signed');
  const c=(s,y,id,h=62)=>{const[n,t]=s.split(' : ');return col(n,t,[],{id,x:40,y,w:920,h})};
  const ordersdb=N('database','Orders database','PostgreSQL',[
    tbl('customers','',['id : uuid, PK','email : text, unique','name : text','created_at : timestamptz'],{id:'t_cust',...at(50,100,240,190)}),
    N('table','orders','',[c('id : uuid, PK',95,'o_id'),c('customer_id : uuid, FK',175,'o_cust'),status,c('total : numeric(12,2)',468,'o_total'),c('placed_at : timestamptz',545,'o_at')],{id:'t_orders',...at(390,100,260,170)}),
    tbl('order_lines','',[col('order_id','uuid, FK',[],{id:'l_order'}),'sku : text','quantity : int','unit_price : numeric(12,2)'],{id:'t_lines',...at(740,100,220,190)}),
    tbl('payments','',[col('order_id','uuid, FK',[],{id:'p_order'}),'charge_id : text, unique','amount : numeric(12,2)'],{id:'t_pay',...at(400,430,240,170)}),
    tbl('outbox','',['id : bigint, PK','topic : text','payload : jsonb','sent_at : timestamptz'],{id:'t_out',...at(740,430,220,170)}),
  ],{id:'ordersdb',shape:'cylinder',...at(690,40,250,190)});
  E('o_cust','t_cust','many to one');E('l_order','t_orders','many to one');E('p_order','t_orders','one to one');

  const comp=(name,desc,kids=[],o={})=>N('component',name,desc,kids,o);
  const root=N('system','Online shop','',[
    N('actor','Shopper','',[],{id:'shopper',icon:'user',shape:'icon',...at(-150,75,110,120)}),
    N('queue','Order events','Paid, shipped, returned',[comp('order.paid','Kept for 7 days'),comp('order.shipped','Kept for 7 days'),comp('order.returned','Kept for 7 days')],{id:'events',icon:'waypoints',shape:'slant',cols:3,...at(40,320,190,150)}),
    N('app','Storefront','Web shop, React',[
      comp('Product page','Photos, price, stock'),comp('Cart drawer','Edit lines before paying'),comp('Checkout page','Address, card, confirm',[
        comp('Address form','Autocompletes by postcode'),comp('Card form','Hosted by the payment provider'),comp('Order summary','Lines, shipping, total')],{cols:3,id:'web_checkout'}),comp('Account','Orders and returns')],{id:'web',icon:'app-window',cols:2,...at(40,60,190,150)}),
    orders,ordersdb,
    N('app','Mobile app','iOS and Android',[comp('Browse','Search and categories'),comp('Barcode scan','Find an item in store'),comp('Push alerts','Shipping updates')],{id:'mobile',icon:'smartphone',cols:3,...at(40,560,190,150)}),
    N('service','Payments service','Charges, refunds and receipts',[
      comp('Charges','One charge per order',[cls('ChargeService','Creates and captures charges',['provider : ProviderClient'],[fn('charge(request)','Charge','const seen = await charges.byKey(request.idempotencyKey);\nif (seen) return seen;\nreturn provider.create(request);'),fn('refund(chargeId)','Refund','return provider.refund(chargeId);')],at(300,100,400,430))],{id:'charges'}),
      comp('Refunds','Full and partial'),comp('Webhooks','Provider callbacks',[],{id:'hooks'}),comp('Ledger','Double-entry record')],{id:'pay',icon:'credit-card',cols:2,...at(320,300,250,190)}),
    N('external','Card provider','Outside our system',[],{id:'stripe',icon:'plug',...at(710,310,210,170)}),
    N('service','Catalog service','Products, prices and stock',[
      comp('Product search','Text and filters'),comp('Pricing','Lists, sales, currencies'),comp('Stock','Counts and holds',[cls('StockLedger','Append-only stock moves',['moves : StockMove[]'],[fn('reserve(lines, ttl)','Hold','await lock(lines.map(l => l.sku));\nassertAvailable(lines);\nreturn holds.create(lines, ttl);')],at(300,100,400,430))],{id:'stock'}),comp('Importer','Nightly supplier feed')],{id:'cat',icon:'package',cols:2,...at(320,560,250,190)}),
    N('database','Catalog database','PostgreSQL',[
      tbl('products','',['sku : text, PK','title : text','brand_id : uuid, FK'],{id:'t_prod'}),tbl('brands','',['id : uuid, PK','name : text'],{id:'t_brand'}),tbl('prices','',['sku : text, FK','currency : char(3)','amount : numeric(12,2)'],{id:'t_price'}),tbl('stock','',['sku : text, FK','on_hand : int','held : int'],{id:'t_stock'})],{id:'catdb',shape:'cylinder',cols:2,...at(690,560,250,190)}),
  ],{id:'root',w:1000,h:780});
  E('shopper','web','buys from');E('pay','events','publishes');E('events','mobile','push alerts');E('web_checkout','OrdersCtl','places orders');E('OrderRepo','t_orders','SQL');E('PayClient','charges','charge');E('charges','stripe','HTTPS');
  E('mobile','cat','browses');E('stock','catdb','SQL');E('t_prod','t_brand','many to one');E('t_price','t_prod','many to one');

  // Fill in positions for boxes that did not give any.
  (function lay(n){
    const H=1000*n.h/n.w,top=Math.min(70,H*.2)+14,k=n.kids;
    if(k.length&&n.rows){
      const wt=q=>q.kind==='method'?2.4:1,sum=k.reduce((s,q)=>s+wt(q),0),u=(H-top-20)/sum;let y=top;
      for(const q of k){q.x=40;q.w=920;q.y=y;q.h=Math.min(u*wt(q)-10,q.kind==='method'?230:120);y+=q.h+10}
    }else if(k.length&&n.cols){
      const rows=Math.ceil(k.length/n.cols),gx=60,gy=46,w=(1000-gx*(n.cols+1))/n.cols,h=Math.min((H-top-gy*rows)/rows,w*.8);
      k.forEach((q,i)=>{q.x=gx+(i%n.cols)*(w+gx);q.y=top+Math.floor(i/n.cols)*(h+gy)+8;q.w=w;q.h=h});
    }
    delete n.cols;delete n.rows;k.forEach(lay);
  })(root);
  return{root,edges};
}
