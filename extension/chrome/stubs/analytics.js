(function(){'use strict';
var noop=function(){},w=window;
var tracker={get:noop,set:noop,send:noop};
var ga=function(){var a=arguments,l=a.length;if(l===0)return;var last=a[l-1];
if(last&&typeof last==='object'&&typeof last.hitCallback==='function'){try{last.hitCallback()}catch(e){}}
if(typeof a[0]==='function'){try{a[0](tracker)}catch(e){}}};
ga.create=function(){return tracker};ga.getByName=function(){return tracker};ga.getAll=function(){return [tracker]};
ga.remove=noop;ga.loaded=true;
var name=w.GoogleAnalyticsObject||'ga';var q=w[name]&&w[name].q;w[name]=ga;
if(Array.isArray(q)){q.forEach(function(args){try{ga.apply(null,args)}catch(e){}});}
var dl=w.dataLayer;if(dl&&typeof dl.push==='function'){var push=dl.push;dl.push=function(o){if(o&&typeof o.eventCallback==='function'){setTimeout(o.eventCallback,1)}return push.apply(this,arguments)};}
w._gaq=w._gaq||{push:noop};
})();