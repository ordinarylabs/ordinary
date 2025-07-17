function main(params, claims) {
    console.log("params: ", JSON.stringify(params), ", claims: ", JSON.stringify(claims));

    const uuid = Ordinary.insertComment({
        reference: params.post_uuid,
        body: params.body,
        author: claims.user
    });

    return uuid;
}