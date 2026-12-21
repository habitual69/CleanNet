(function(){'use strict';
var noop=function(){};
var w=window;var q=w.apstag&&w.apstag._Q;
w.apstag={_Q:[],init:noop,setDisplayBids:noop,targetingKeys:function(){return []},
fetchBids:function(cfg,cb){if(typeof cb==='function'){try{cb([])}catch(e){}}}};
})();