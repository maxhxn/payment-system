

#[allow(unused)]

pub async fn new_payment_event() {
    /*
    1 convert incoming event to valid event e.try_from(e)?
    2 check if user and merchant are in accounts table if not insert if yes move 
      forward
    3 db txn
        - check the checkout_id on conflict check request hash if hash is same then 
          its retry else key is being used for different hash give 422 error
        - insert into payment_event table
        - insert into payment_order table
    4 create PSP session per order
        "user will be redirected to the psp's provided page for card info"
        "with a payment id which client can use to check payment status"
    */
    todo!()
}


#[allow(unused)]

pub async fn payment_status() {
    // get given payment id from client and sent them the status
    todo!()
}